//! Companies. An author is always a person; a company is where the money of some of their
//! projects goes: the ledger of a CHELEK company, which divides it among the seats. The company
//! has no account here. What is done in its name is done by its own proposal: this site writes
//! the proposal's file, watches the company's contract for it, and acts when it has passed.
use crate::accounts::notice;
use crate::db::now;
use crate::error::{self as err, Api};
use crate::resolve::clean;
use crate::web::{limit, Maybe, Me, S};
use crate::{backers, identity, monthly, projects, works, App, ChainCtx};
use akhuzan_market::crypto::{hex_decode, hex_encode, random, sha256};
use akhuzan_market::eth::{checksum, keccak256, parse_address};
use anyhow::{anyhow, bail, Result};
use axum::extract::{Path, State};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// The standard, the same on every chain (chelek base/chelek/standard/CODEHASH.md).
const DEPLOYER: &str = "4e59b44847b379578588920ca78fbf26c0b4956c";
const LOGIC: &str = "fd7a30a6e27b91e3d40e1d8bb720a84e1ddd1f76";
const LEDGER_LOGIC: &str = "5b372b04f569a3af547adcbdfe1c75a42947ed70";
/// The roles a holder's and a manager's address have in a Zikaron identity.
pub const ROLES: [&str; 2] = ["chelek-holder", "chelek-manager"];
const ANCHOR_ABI: &str = r#"[{"inputs":[{"internalType":"bytes32","name":"hash","type":"bytes32"}],"name":"anchor","outputs":[],"stateMutability":"nonpayable","type":"function"}]"#;
const MONTHLY_ABI: &str = r#"[{"inputs":[{"internalType":"bytes32[]","name":"ids","type":"bytes32[]"}],"name":"cancel","outputs":[],"stateMutability":"nonpayable","type":"function"},{"inputs":[{"internalType":"address","name":"to","type":"address"}],"name":"cancelAll","outputs":[],"stateMutability":"nonpayable","type":"function"}]"#;

fn pad(a: &str) -> String { format!("{:0>64}", a.trim_start_matches("0x").to_lowercase()) }
fn sel(s: &str) -> String { hex_encode(&keccak256(s.as_bytes())[..4]) }
fn num(h: &str) -> u128 { let t = h.trim_start_matches('0'); if t.len() > 32 { u128::MAX } else { u128::from_str_radix(t, 16).unwrap_or(0) } }
fn create2(from: &str, salt: &str, logic: &str) -> String {
    let init = keccak256(&hex_decode(&format!("3d602d80600a3d3981f3363d3d373d3d3d363d73{logic}5af43d82803e903d91602b57fd5bf3")).unwrap_or_default());
    format!("0x{}", hex_encode(&keccak256(&hex_decode(&format!("ff{}{}{}", from.trim_start_matches("0x"), salt, hex_encode(&init))).unwrap_or_default())[12..]))
}
fn chain(app: &App) -> &ChainCtx { &app.chains[0] }
/// One question to a contract. An answer of nothing, or a refusal, is an empty string.
async fn ask(c: &ChainCtx, to: &str, data: String, at: &str) -> Result<String> {
    match c.rpc.call("eth_call", json!([{"to": to, "data": format!("0x{data}")}, at])).await { Ok(v) => Ok(v.as_str().unwrap_or("0x").trim_start_matches("0x").to_string()), Err(e) if e.to_string().contains("revert") => Ok(String::new()), Err(e) => Err(e) }
}

/// What the chain says of an address, when it is a company of the standard.
pub struct Real { pub ledger: String, pub over: bool }
/// The address is a company when it is the one its founding salt leads to through the public
/// deployer: whatever stands there otherwise can say what it likes.
pub async fn real(app: &App, a: &str) -> Result<Option<Real>> {
    let c = chain(app);
    let salt = ask(c, a, sel("foundingSalt()"), "latest").await?;
    if salt.len() != 64 || num(&salt) == 0 || create2(DEPLOYER, &salt, LOGIC) != a { return Ok(None) }
    let (l, s) = tokio::try_join!(ask(c, a, sel("ledger()"), "latest"), ask(c, a, sel("successor()"), "latest"))?;
    let ledger = create2(a, &format!("{:064x}", 1), LEDGER_LOGIC);
    if l.len() != 64 || format!("0x{}", &l[24..]) != ledger { return Ok(None) }
    Ok(Some(Real { ledger, over: num(&s) != 0 }))
}
/// `holder`, `manager`, or nothing, at this moment.
async fn standing(app: &App, company: &str, who: &str) -> Result<Option<&'static str>> {
    let c = chain(app);
    let (h, m) = tokio::try_join!(ask(c, company, format!("{}{}", sel("holds(address)"), pad(who)), "latest"), ask(c, company, format!("{}{}", sel("managerOf(address)"), pad(who)), "latest"))?;
    Ok(if h.len() == 64 && num(&h) == 1 { Some("holder") } else if m.len() >= 64 && num(&m[..64]) == 1 { Some("manager") } else { None })
}

// ---------- what is kept

pub struct Company { pub address: String, pub ledger: String, pub name: String, pub about: String, pub price: Option<String>, version: String, pub state: String, hidden: Option<String>, at: i64, read: i64 }
const COLS: &str = "address,ledger,name,about,price,version,state,hidden,at,read_at";
fn row(r: &rusqlite::Row) -> rusqlite::Result<Company> { Ok(Company { address: r.get(0)?, ledger: r.get(1)?, name: r.get(2)?, about: r.get(3)?, price: r.get(4)?, version: r.get(5)?, state: r.get(6)?, hidden: r.get(7)?, at: r.get(8)?, read: r.get(9)? }) }
/// A company known here: one with a page, or one some project's money goes to.
pub fn load(app: &App, a: &str) -> Option<Company> { app.db.run(|c| c.query_row(&format!("SELECT {COLS} FROM companies WHERE address=?"), [a], row).optional()).ok().flatten() }
/// Its page stands: opened by its own proposal, not closed, not taken down.
pub fn open(app: &App, a: &str) -> Option<Company> { load(app, a).filter(|c| ["open", "over"].contains(&c.state.as_str()) && c.hidden.is_none()) }
pub fn firm(app: &App, a: &str) -> Option<Value> { title(app, a).map(|n| json!({"address": a, "name": n})) }
pub fn title(app: &App, a: &str) -> Option<String> { open(app, a).map(|c| c.name) }
pub fn brief(app: &App, a: &str) -> Value { json!({"address": a, "name": open(app, a).map(|c| c.name)}) }
/// As an author would be shown in a list.
pub fn face(app: &App, a: &str) -> Option<Value> { open(app, a).map(|c| json!({"root": a, "name": c.name, "avatar": null, "verified": false, "company": true, "takes": c.state == "open"})) }
/// The accounts here that hold a seat in it or manage it, as far as they have said so.
pub fn people(app: &App, a: &str) -> Vec<String> {
    let v: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT DISTINCT root FROM memberships WHERE company=? AND state='ok'")?; let r = s.query_map([a], |r| r.get(0))?.collect(); r }).unwrap_or_default();
    v.iter().filter_map(|r| identity::kept(app, r)).flat_map(|x| x.0.here).collect()
}
pub fn is_member(app: &App, a: &str, account: &str) -> bool { people(app, a).iter().any(|x| x == account) }
/// Whom a payment is told to: the author, and the company's people when it is the company's.
pub fn hears(app: &App, root: &str, project: Option<&str>) -> Vec<String> {
    let of = match project { Some(p) => projects::load(app, p).and_then(|p| p.company), None => Some(root.to_string()) };
    let mut v = identity::kept(app, root).map(|a| a.0.here).unwrap_or_default();
    if let Some(c) = of { for x in people(app, &c) { if !v.contains(&x) { v.push(x) } } }
    v
}
/// How much of what arrives the company keeps before the seats divide the rest.
pub async fn retention(app: &App, a: &str) -> Option<Value> {
    let c = chain(app);
    ask(c, a, format!("{}{}", sel("retention(address)"), pad(&c.cfg.usdc)), "latest").await.ok().filter(|x| x.len() == 320).map(|x| json!({"bps": num(&x[..64]) as u64, "cap": num(&x[64..128]).to_string(), "days": num(&x[128..192]) as u64 / 86400}))
}
/// Read again when what is kept is older than `age`: where the money goes, and whether the
/// company still takes any.
pub async fn lately(app: &App, a: &str, age: i64) -> Result<Company> {
    let c = load(app, a).ok_or_else(|| anyhow!("unknown company"))?;
    if now() - c.read <= age { return Ok(c) }
    let r = real(app, a).await?.ok_or_else(|| anyhow!("no company at {a}"))?;
    app.db.run(|d| d.execute("UPDATE companies SET ledger=?, state=CASE WHEN ? AND state='open' THEN 'over' ELSE state END, read_at=? WHERE address=?", params![r.ledger, r.over, now(), a]))?;
    if r.over && c.state == "open" { ended(app, a, None, "over"); say(app, a) }
    load(app, a).ok_or_else(|| anyhow!("unknown company"))
}
fn say(app: &App, a: &str) { app.bus.say(format!("author:{a}"), "author", json!({"root": a})) }
/// The money stops, as far as this site goes; each reader is told.
fn ended(app: &App, a: &str, project: Option<&str>, why: &str) {
    match project { Some(p) => monthly::closed_for(app, "project=?", p, why), None => monthly::closed_for(app, "company=?", a, why) }
}

// ---------- a member's own word: which companies stand beside the name

fn memberships(app: &App, root: &str) -> Vec<Value> {
    app.db.run(|c| { let mut s = c.prepare("SELECT company,role,state,shown,checked_at FROM memberships WHERE root=? ORDER BY at")?; let r = s.query_map([root], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, bool>(3)?, r.get::<_, i64>(4)?)))?.collect::<rusqlite::Result<Vec<_>>>(); r }).unwrap_or_default()
        .into_iter().map(|(a, role, state, shown, at)| json!({"address": a, "name": title(app, &a), "open": open(app, &a).is_some(), "role": role, "state": state, "shown": shown, "checked": at})).collect()
}
/// The one shown beside the name.
pub fn beside(app: &App, root: &str) -> Option<Value> {
    app.db.run(|c| c.query_row("SELECT company,role FROM memberships WHERE root=? AND state='ok' AND shown=1", [root], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).optional()).ok().flatten().map(|(a, role)| json!({"address": a, "name": title(app, &a), "price": open(app, &a).filter(|c| c.state == "open").and_then(|c| c.price), "role": role}))
}
/// Asks the company about every address the identity has under the two roles.
async fn hold(app: &Arc<App>, root: &str, a: &str) -> Result<Option<&'static str>> {
    let who = identity::kept(app, root).map(|x| x.0.seats).unwrap_or_default();
    let mut got = None;
    for (_, w) in &who { match standing(app, a, w).await? { Some("holder") => { got = Some("holder"); break } Some(x) => got = Some(x), None => {} } }
    app.db.run(|c| match got { Some(r) => c.execute("UPDATE memberships SET role=?, state='ok', checked_at=? WHERE root=? AND company=?", params![r, now(), root, a]), None => c.execute("UPDATE memberships SET state='gone', checked_at=? WHERE root=? AND company=?", params![now(), root, a]) })?;
    Ok(got)
}
fn mine_of(app: &App, a: &str) -> Api<String> { identity::root_of(app, a).ok_or_else(|| err::coded(403, "E_NOT_AUTHOR")) }
pub async fn mine(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    let root = identity::root_of(&app, &a);
    let acts: Vec<Value> = acts(&app, "by_account=? AND state<>'dropped' ORDER BY at DESC LIMIT 50", [&a]).iter().map(|x| x.json(&app)).collect();
    Ok(Json(json!({"companies": root.as_deref().map(|r| memberships(&app, r)).unwrap_or_default(), "seats": root.as_deref().and_then(|r| identity::kept(&app, r)).map(|x| x.0.seats.len()).unwrap_or(0), "root": root, "acts": acts})))
}
fn address(t: &str) -> Api<String> { parse_address(t.trim()).ok_or_else(|| err::form("address")) }
pub async fn join(State(app): S, Me(a): Me, Path(t): Path<String>) -> Api<Json<Value>> {
    limit(&app, &a, "company", 12)?;
    let (root, t) = (mine_of(&app, &a)?, address(&t)?);
    identity::at_most(&app, &root, 5).await.map_err(|e| err::unread(e.to_string()))?;
    real(&app, &t).await.map_err(|e| err::unread(e.to_string()))?.ok_or_else(|| err::coded(404, "E_NO_COMPANY"))?;
    app.db.run(|c| c.execute("INSERT OR IGNORE INTO memberships(root,company,role,state,shown,at,checked_at) VALUES(?1,?2,'','gone',NOT EXISTS(SELECT 1 FROM memberships WHERE root=?1 AND shown=1),?3,?3)", params![root, t, now()]))?;
    let mut got = hold(&app, &root, &t).await.map_err(|e| err::unread(e.to_string()))?;
    // Signed in a moment ago, perhaps: the identity is read once more before anybody is refused.
    if got.is_none() { tokio::time::sleep(Duration::from_secs(2)).await; identity::refresh(&app, &root).await.map_err(|e| err::unread(e.to_string()))?; got = hold(&app, &root, &t).await.map_err(|e| err::unread(e.to_string()))?; }
    if got.is_none() { app.db.run(|c| c.execute("DELETE FROM memberships WHERE root=? AND company=?", [&root, &t]))?; return Err(err::coded(403, "E_NOT_MEMBER")) }
    say(&app, &root); say(&app, &t);
    mine(State(app), Me(a)).await
}
#[derive(Deserialize)]
pub struct Shown { company: Option<String> }
pub async fn shown(State(app): S, Me(a): Me, Json(q): Json<Shown>) -> Api<Json<Value>> {
    let root = mine_of(&app, &a)?;
    app.db.run(|c| c.execute("UPDATE memberships SET shown=coalesce(company=?,0) WHERE root=?", params![q.company, root]))?;
    say(&app, &root);
    mine(State(app), Me(a)).await
}
pub async fn part(State(app): S, Me(a): Me, Path(t): Path<String>) -> Api<Json<Value>> {
    let root = mine_of(&app, &a)?;
    app.db.run(|c| c.execute("DELETE FROM memberships WHERE root=? AND company=?", [&root, &t.to_lowercase()]))?;
    say(&app, &root); say(&app, &t.to_lowercase());
    mine(State(app), Me(a)).await
}

// ---------- the page

pub async fn show(State(app): S, Maybe(me): Maybe, Path(t): Path<String>) -> Api<Json<Value>> {
    let t = address(&t)?;
    let Some(c) = load(&app, &t).filter(|c| c.state != "none") else {
        let r = real(&app, &t).await.map_err(|e| err::unread(e.to_string()))?;
        return Ok(Json(json!({"address": t, "real": r.is_some(), "over": r.is_some_and(|r| r.over), "open": false})));
    };
    if let Some(rule) = &c.hidden { return Ok(Json(json!({"address": t, "real": true, "hidden": rule}))) }
    let c = lately(&app, &t, 60).await.unwrap_or(c);
    let kept = retention(&app, &t).await;
    let roots: Vec<(String, String)> = app.db.run(|d| { let mut s = d.prepare("SELECT root,role FROM memberships WHERE company=? AND state='ok' AND shown=1 ORDER BY at")?; let r = s.query_map([&t], |r| Ok((r.get(0)?, r.get(1)?)))?.collect(); r })?;
    let members: Vec<Value> = roots.iter().filter(|(r, _)| crate::bindings::joined(&app, r)).map(|(r, role)| { let mut v = works::face_of(&app, r); v["role"] = json!(role); v }).collect();
    let member = me.as_deref().is_some_and(|m| is_member(&app, &t, m));
    Ok(Json(json!({"address": t, "root": t, "company": true, "real": true, "open": c.state != "closed", "state": c.state, "over": c.state == "over", "name": c.name, "about": c.about, "price": c.price, "payout": {"address": c.ledger}, "ledger": c.ledger, "retention": kept, "members": members, "member": member, "since": c.at,
        "projects": projects::shown_of_company(&app, &t), "supporters": backers::of_root(&app, &t, me.as_deref())})))
}

// ---------- a proposal of the company's: written here, posted by one of its people

/// `company.open`, `company.edit`, `company.close`, `project.open`, `project.edit`,
/// `project.end`, `subs.end`.
struct Act { id: String, company: String, kind: String, project: Option<String>, hash: String, files: Value, calls: Value, contents: Value, from: i64, proposal: Option<i64>, state: String, why: Option<String>, deadline: i64, expiry: i64, by: String, at: i64 }
const ACT: &str = "id,company,kind,project,file_hash,files,calls,contents,from_id,proposal,state,why,deadline,expiry,by_account,at";
fn acts(app: &App, wh: &str, p: impl rusqlite::Params) -> Vec<Act> {
    let j = |s: String| serde_json::from_str(&s).unwrap_or_default();
    app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {ACT} FROM acts WHERE {wh}"))?; let r = s.query_map(p, |r| Ok(Act { id: r.get(0)?, company: r.get(1)?, kind: r.get(2)?, project: r.get(3)?, hash: r.get(4)?, files: j(r.get(5)?), calls: j(r.get(6)?), contents: j(r.get(7)?), from: r.get(8)?, proposal: r.get(9)?, state: r.get(10)?, why: r.get(11)?, deadline: r.get(12)?, expiry: r.get(13)?, by: r.get(14)?, at: r.get(15)? }))?.collect(); r }).unwrap_or_default()
}
impl Act {
    fn title(&self) -> Option<&str> { self.contents.as_array().and_then(|l| l.last()).and_then(|c| c["title"].as_str().or(c["name"].as_str())) }
    fn json(&self, app: &App) -> Value { json!({"id": self.id, "kind": self.kind, "company": brief(app, &self.company), "project": self.project.as_deref().and_then(|p| projects::load(app, p)).map(|p| json!({"id": p.id, "title": p.title})), "title": self.title(), "proposal": self.proposal, "state": self.state, "why": self.why, "deadline": self.deadline, "expiry": self.expiry, "at": self.at}) }
}
impl Company { pub fn taken_down(&self) -> bool { self.hidden.is_some() } }
/// The number of the proposal by which a project stands as it does.
pub fn agreed(app: &App, project: &str) -> Option<i64> { app.db.run(|c| c.query_row("SELECT proposal FROM acts WHERE project=? AND state='passed' ORDER BY proposal DESC LIMIT 1", [project], |r| r.get(0)).optional()).ok().flatten() }
/// A draft that goes another way no longer waits for what was written for it.
pub fn drop_acts(app: &App, project: &str, but: Option<&str>) { let _ = app.db.run(|c| c.execute("UPDATE acts SET state='dropped' WHERE project=? AND state IN ('written','posted','due') AND company IS NOT ?", params![project, but])); }
/// The draft or the change now under way for a project.
pub fn act_of(app: &App, project: &str) -> Option<Value> { acts(app, "project=? AND state<>'dropped' ORDER BY at DESC LIMIT 1", [project]).first().map(|a| a.json(app)) }

/// The one way of writing it that the law of proposals takes: keys in order, nothing between.
fn canon(v: &Value) -> Vec<u8> { let b = v.to_string().into_bytes(); zikaron::json::parse(&b).map(|v| zikaron::json::canon_bytes(&v)).unwrap_or(b) }
fn hash(b: &[u8]) -> String { format!("0x{}", hex_encode(&sha256(b))) }
fn usdc(v: &str) -> String { let n: u128 = v.parse().unwrap_or(0); let t = format!("{}.{:06}", n / 1_000_000, n % 1_000_000); t.trim_end_matches('0').trim_end_matches('.').to_string() }

/// Writes the proposal: the file the company's people read and post, byte for byte.
async fn write(app: &Arc<App>, by: &str, company: &str, project: Option<&str>, contents: Vec<Value>, en: bool) -> Api<String> {
    let c = chain(app);
    let unread = |e: anyhow::Error| err::unread(e.to_string());
    let r = real(app, company).await.map_err(unread)?.ok_or_else(|| err::coded(404, "E_NO_COMPANY"))?;
    if r.over { return Err(err::coded(409, "E_COMPANY_OVER")) }
    app.db.run(|d| d.execute("INSERT OR IGNORE INTO companies(address,ledger,name,about,version,state,at,read_at) VALUES(?,?,'','','','none',?,?)", params![company, r.ledger, now(), now()]))?;
    let id = hex_encode(&random::<8>()?);
    let kind = contents.last().and_then(|c| c["act"].as_str()).unwrap_or("").to_string();
    let (mut calls, mut docs, mut files, mut bytes) = (vec![], vec![], vec![], vec![]);
    for (i, x) in contents.iter().enumerate() {
        let mut x = x.clone();
        x["v"] = json!("nedavah.act/1"); x["site"] = json!(app.cfg.origin); x["chain"] = json!(c.cfg.id); x["company"] = json!(company); x["ledger"] = json!(r.ledger); x["id"] = json!(id);
        let b = canon(&x);
        let name = format!("nedavah-{}.json", i + 1);
        calls.push(json!({"to": c.cfg.registry, "value": "0", "data": format!("0x{}{}", sel("anchor(bytes32)"), &hash(&b)[2..])}));
        docs.push(json!({"sha256": hash(&b), "kind": "nedavah.act/1", "name": name}));
        files.push(json!({"name": name, "text": String::from_utf8_lossy(&b)}));
        bytes.push(x);
    }
    docs.push(json!({"sha256": hash(ANCHOR_ABI.as_bytes()), "kind": "abi", "name": "ZikaronRegistry.abi.json"}));
    files.push(json!({"name": "ZikaronRegistry.abi.json", "text": ANCHOR_ABI}));
    // What stands in the subscriptions' contract ends by the same proposal.
    let mut over = (0usize, 0u128);
    if let Some(at) = &c.cfg.monthly {
        let standing = match kind.as_str() { "company.close" | "subs.end" => monthly::standing(app, "to_address=?", &r.ledger), "project.end" => monthly::standing(app, "project=?", project.unwrap_or("")), _ => vec![] };
        over = (standing.len(), standing.iter().map(|x| x.1).sum());
        let data = match kind.as_str() { "company.close" | "subs.end" => Some(format!("0x{}{}", sel("cancelAll(address)"), pad(&r.ledger))), "project.end" if !standing.is_empty() => Some(format!("0x{}{:064x}{:064x}{}", sel("cancel(bytes32[])"), 32, standing.len(), standing.iter().map(|x| pad(&x.0)).collect::<String>())), _ => None };
        if let Some(d) = data { calls.push(json!({"to": at, "value": "0", "data": d})); docs.push(json!({"sha256": hash(MONTHLY_ABI.as_bytes()), "kind": "abi", "name": "Monthly.abi.json"})); files.push(json!({"name": "Monthly.abi.json", "text": MONTHLY_ABI})); }
    }
    let note = tell(app, &bytes, &r.ledger, over, en);
    let p = canon(&json!({"v": "chelek.proposal/1", "chain": c.cfg.id, "calls": calls, "documents": docs, "tags": ["nedavah", kind], "note_md": note}));
    files.insert(0, json!({"name": "proposal.json", "text": String::from_utf8_lossy(&p)}));
    let n = ask(c, company, sel("proposalCount()"), "latest").await.map_err(unread)?;
    if n.len() != 64 { return Err(err::unread("the company")) }
    app.db.run(|d| {
        // One not posted yet makes room for this one.
        d.execute("UPDATE acts SET state='dropped' WHERE state='written' AND company=?1 AND by_account=?2 AND kind=?3 AND project IS ?4", params![company, by, kind, project])?;
        d.execute(&format!("INSERT INTO acts({ACT}) VALUES(?,?,?,?,?,?,?,?,?,NULL,'written',NULL,0,0,?,?)"), params![id, company, kind, project, hash(&p), json!(files).to_string(), json!(calls).to_string(), json!(bytes).to_string(), num(&n) as i64, by, now()])
    })?;
    Ok(id)
}
/// The words beside the proposal, made of its own contents: nobody can add to them.
fn tell(app: &App, l: &[Value], ledger: &str, over: (usize, u128), en: bool) -> String {
    let mut o = String::new();
    let t = |zh: &'static str, e: &'static str| if en { e } else { zh };
    let c = t("：", ": ");
    // What people typed stands as plain words: it cannot make a heading or a link of itself.
    let s = |x: &Value, k: &str| x[k].as_str().unwrap_or("").chars().fold(String::new(), |mut o, c| { if "\\`*_[]<>#|!".contains(c) { o.push('\\') } o.push(if c == '\n' { ' ' } else { c }); o });
    let price = |x: &Value| match x["price"].as_str().map(usdc) { Some(p) if en => format!("- Subscription: {p} USDC a month\n"), Some(p) => format!("- 订阅价：每月 {p} USDC\n"), None => t("- 不开放订阅\n", "- Subscriptions are not open\n").into() };
    let ends = || match (over.0, usdc(&over.1.to_string())) { (0, _) => t("- 目前没有进行中的订阅\n", "- There are no active subscriptions\n").into(), (n, m) if en => format!("- Ends {n} subscriptions in the contract, {m} USDC a month in total. They cannot be restored; readers would have to subscribe again\n"), (n, m) => format!("- 在合约中结束 {n} 份订阅，每月合计 {m} USDC。结束后无法恢复，读者需重新订阅\n") };
    for x in l {
        match x["act"].as_str().unwrap_or("") {
            k @ ("company.open" | "company.edit") => {
                o += if k == "company.open" { t("## 在 nedavah 开通公司页\n\n", "## Open a company page on nedavah\n\n") } else { t("## 修改 nedavah 上的公司页\n\n", "## Change the company page on nedavah\n\n") };
                o += &format!("- {}{c}{}\n", t("公司名称", "Company name"), s(x, "name"));
                if !s(x, "about").is_empty() { o += &format!("- {}{c}{}\n", t("简介", "About"), s(x, "about")) }
                o += &price(x);
                o += &format!("- {}{c}{}/c/{}\n", t("网址", "Address"), app.cfg.origin, s(x, "company"));
            }
            "company.close" => { o += t("## 关闭 nedavah 上的公司页\n\n- 公司页与全部公司项目停止收款，且无法重新开通\n", "## Close the company page on nedavah\n\n- The page and all company projects stop accepting support, and the page cannot be reopened\n"); o += &ends() }
            "subs.end" => { o += t("## 结束读者给公司的全部订阅\n\n- 公司页与公司项目保留，读者可重新订阅\n", "## End all of readers\u{2019} subscriptions to the company\n\n- The page and the projects stay, and readers can subscribe again\n"); o += &ends() }
            k => {
                o += match k { "project.open" => t("## 在 nedavah 开设公司项目\n\n", "## Open a company project on nedavah\n\n"), "project.edit" => t("## 修改 nedavah 上的公司项目\n\n", "## Change a company project on nedavah\n\n"), _ => t("## 撤下 nedavah 上的公司项目\n\n", "## Withdraw a company project from nedavah\n\n") };
                o += &format!("- {}{c}{}\n", t("项目", "Project"), s(x, "title"));
                if k == "project.end" { o += t("- 项目停止收款，且无法恢复\n", "- The project stops accepting support for good\n"); o += &ends() } else {
                    if !s(x, "about").is_empty() { o += &format!("- {}{c}{}\n", t("介绍", "About"), s(x, "about")) }
                    if !s(x, "purpose").is_empty() { o += &format!("- {}{c}{}\n", t("款项用途", "Use of funds"), s(x, "purpose")) }
                    o += &price(x);
                    o += &format!("- {}{c}{}{}{}\n", t("发起人", "Started by"), s(x, "byName"), t("，Zikaron 身份 ", ", Zikaron identity "), s(x, "by"));
                }
                o += &format!("- {}{c}{}/p/{}\n", t("网址", "Address"), app.cfg.origin, s(x, "project"));
            }
        }
        o += "\n";
    }
    let at = checksum(ledger);
    o + &if en { format!("What readers pay goes into the company\u{2019}s dividend ledger {at}. After the company\u{2019}s own retention, the rest is divided among shareholders by seat.\n") } else { format!("读者支付的款项进入公司的分红账本 {at}，按公司的规则留成后，其余按席位分给股东。\n") }
}

#[derive(Deserialize)]
pub struct Wish { kind: String, #[serde(default)] lang: String, #[serde(default)] name: String, #[serde(default)] about: String, price: Option<String>, project: Option<String>, #[serde(default)] title: String, #[serde(default)] purpose: String }
pub fn page_of(name: &str, about: &str, price: Option<String>) -> Api<Value> {
    let name = clean(name, 40);
    if name.is_empty() { return Err(err::form("name")) }
    let mut v = json!({"act": "company.open", "name": name, "about": projects::text(about, 1000)});
    if let Some(p) = monthly::priced(price)? { v["price"] = json!(p) }
    Ok(v)
}
pub async fn wish(State(app): S, Me(a): Me, Path(t): Path<String>, Json(q): Json<Wish>) -> Api<Json<Value>> {
    limit(&app, &a, "act", 10)?;
    let t = address(&t)?;
    let at = load(&app, &t).filter(|c| c.state != "none");
    if at.as_ref().is_some_and(|c| c.state == "closed") { return Err(err::coded(409, "E_COMPANY_CLOSED")) }
    let stands = || at.as_ref().map(|c| c.version.clone()).ok_or_else(|| err::missing("company"));
    let of = |p: &Option<String>| p.as_deref().and_then(|p| projects::load(&app, p)).filter(|p| p.company.as_deref() == Some(&t) && (p.stage == "on" || p.stage == "done" && q.kind == "project.end")).ok_or_else(|| err::missing("project"));
    let x = match q.kind.as_str() {
        "company.open" => { if at.is_some() { return Err(err::taken("company")) } page_of(&q.name, &q.about, q.price)? }
        "company.edit" => { let mut v = page_of(&q.name, &q.about, q.price)?; v["act"] = json!("company.edit"); v["prev"] = json!(stands()?); v }
        "company.close" | "subs.end" => json!({"act": q.kind, "prev": stands()?}),
        "project.edit" => { let p = of(&q.project)?; projects::content(&app, &p, "project.edit", &q.title, &q.about, &q.purpose, q.price)? }
        "project.end" => { let p = of(&q.project)?; json!({"act": "project.end", "project": p.id, "title": p.title, "prev": p.version}) }
        _ => return Err(err::form("kind")),
    };
    Ok(Json(json!({"id": write(&app, &a, &t, q.project.as_deref(), vec![x], q.lang == "en").await?})))
}
/// A project whose money is to go to a company: with the company's page, when that is not there.
pub async fn begin(app: &Arc<App>, by: &str, company: &str, p: &projects::Project, page: Option<Value>, en: bool) -> Api<String> {
    let there = load(app, company).filter(|c| c.state != "none");
    if there.as_ref().is_some_and(|c| c.state != "open") { return Err(err::coded(409, "E_COMPANY_CLOSED")) }
    let mut l = vec![];
    if there.is_none() { l.push(page.ok_or_else(|| err::form("name"))?) }
    l.push(projects::content(app, p, "project.open", &p.title, &p.about, &p.purpose, p.price.clone())?);
    write(app, by, company, Some(&p.id), l, en).await
}
pub async fn act(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let x = acts(&app, "id=? AND by_account=?", [&id, &a]).into_iter().next().ok_or_else(|| err::missing("proposal"))?;
    let mut v = x.json(&app);
    v["files"] = x.files.clone(); v["contents"] = x.contents.clone(); v["hash"] = json!(x.hash);
    Ok(Json(v))
}

// ---------- watching the companies

pub async fn run(app: Arc<App>) {
    let mut n = 0u64;
    loop {
        let mut by: BTreeMap<String, Vec<Act>> = BTreeMap::new();
        for x in acts(&app, "state IN ('written','posted','due') AND at>? ORDER BY at", [now() - 200 * 86400]) { by.entry(x.company.clone()).or_default().push(x) }
        for (a, l) in by { if let Err(e) = watch(&app, &a, l).await { tracing::warn!("company {a}: {e:#}") } }
        // Who holds what, and where a company's ledger is, once a day; the sample more often.
        if n.is_multiple_of(if app.cfg.sample { 5 } else { 20 }) {
            let old = now() - if app.cfg.sample { 10 } else { 86400 };
            let m: Vec<(String, String)> = app.db.run(|c| { let mut s = c.prepare("SELECT root,company FROM memberships WHERE checked_at<? ORDER BY checked_at LIMIT 20")?; let r = s.query_map([old], |r| Ok((r.get(0)?, r.get(1)?)))?.collect(); r }).unwrap_or_default();
            for (r, c) in m { let was = beside(&app, &r); if hold(&app, &r, &c).await.is_ok() && beside(&app, &r) != was { say(&app, &r); say(&app, &c) } }
            let v: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT address FROM companies WHERE state='open' AND read_at<? LIMIT 20")?; let r = s.query_map([old], |r| r.get(0))?.collect(); r }).unwrap_or_default();
            for a in v { let _ = lately(&app, &a, 5).await; }
        }
        n += 1;
        tokio::time::sleep(Duration::from_secs(if app.cfg.sample { 2 } else { 30 })).await;
    }
}
/// What the contract keeps of a proposal, word by word.
async fn read(c: &ChainCtx, a: &str, id: i64, at: &str) -> Result<Vec<String>> { let h = ask(c, a, format!("{}{id:064x}", sel("proposalOf(uint256)")), at).await?; if h.len() != 704 { bail!("proposal {id}: {} digits", h.len()) } Ok((0..11).map(|k| h[k * 64..k * 64 + 64].to_string()).collect()) }
async fn watch(app: &Arc<App>, a: &str, l: Vec<Act>) -> Result<()> {
    let c = chain(app);
    let at = format!("0x{:x}", c.rpc.block_number().await?.saturating_sub(c.cfg.confirmations));
    let count = num(&ask(c, a, sel("proposalCount()"), &at).await?) as i64;
    let mut known: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    let mut l: Vec<(Act, Vec<(i64, &'static str, Option<&'static str>, i64, i64)>)> = l.into_iter().map(|x| (x, vec![])).collect();
    for (x, found) in &mut l {
        // Every proposal that carries this very file: somebody may have posted it with other calls.
        let mut from = x.from;
        for id in x.from..count {
            if let std::collections::btree_map::Entry::Vacant(e) = known.entry(id) { e.insert(read(c, a, id, &at).await?); }
            let w = &known[&id];
            if format!("0x{}", w[7]) != x.hash { if found.is_empty() { from = id + 1 } continue }
            let (deadline, expiry) = (num(&w[3]) as i64, num(&w[4]) as i64);
            // The file's fingerprint is the poster's word; what the company will do is in the calls.
            let (calls, issue) = tokio::try_join!(ask(c, a, format!("{}{id:064x}", sel("callsOf(uint256)")), &at), ask(c, a, format!("{}{id:064x}", sel("issueOf(uint256)")), &at))?;
            let same = calls == encoded(&x.calls) && issue == format!("{:064x}{:064x}", 32, 0) && num(&w[8]) == 0 && num(&w[9]) == 0;
            let (state, why) = if !same { ("refused", Some("calls")) } else { match num(&w[1]) { 1 | 3 => ("passed", None), 2 => ("objected", None), _ if now() > expiry => ("expired", None), _ if now() >= deadline => ("due", None), _ => ("posted", None) } };
            found.push((id, state, why, deadline, expiry));
        }
        if from != x.from { app.db.run(|d| d.execute("UPDATE acts SET from_id=? WHERE id=?", params![from, x.id]))?; }
    }
    // What passed first stands first: two changes of one version are settled by the chain's order.
    let rank = |s: &str| match s { "passed" => 0, "due" => 1, "posted" => 2, "refused" => 4, _ => 3 };
    let mut l: Vec<_> = l.into_iter().filter_map(|(x, f)| f.into_iter().min_by_key(|y| (rank(y.1), y.0)).map(|y| (x, y))).collect();
    l.sort_by_key(|(_, y)| y.0);
    for (x, (id, state, why, deadline, expiry)) in l {
        // It may have been dropped while the chain was being read.
        if acts(app, "id=? AND state IN ('written','posted','due')", [&x.id]).is_empty() { continue }
        let (state, why) = if state == "passed" { match apply(app, &x)? { None => ("passed", None), Some(w) => ("refused", Some(w)) } } else { (state, why) };
        if state == x.state && x.proposal == Some(id) && x.deadline == deadline { continue }
        app.db.run(|d| d.execute("UPDATE acts SET proposal=?, state=?, why=?, deadline=?, expiry=? WHERE id=?", params![id, state, why, deadline, expiry, x.id]))?;
        if ["passed", "objected", "expired", "refused", "due"].contains(&state) { notice(app, &x.by, "act", json!({"id": x.id, "kind": x.kind, "state": state, "title": x.title(), "project": x.project, "company": x.company})) }
        app.bus.me(&x.by, "act", json!({"id": x.id}));
        if let Some(p) = x.project.as_deref().and_then(|p| projects::load(app, p)) { say(app, &p.root) }
        say(app, a);
    }
    Ok(())
}
/// The calls as the contract hands them back.
fn encoded(v: &Value) -> String {
    let l = v.as_array().cloned().unwrap_or_default();
    let (mut heads, mut body) = (String::new(), String::new());
    for x in &l {
        let d = x["data"].as_str().unwrap_or("").trim_start_matches("0x").to_lowercase();
        heads += &format!("{:064x}", l.len() * 32 + body.len() / 2);
        body += &format!("{}{:064x}{:064x}{:064x}{d}{}", pad(x["to"].as_str().unwrap_or("")), 0, 96, d.len() / 2, "0".repeat((64 - d.len() % 64) % 64));
    }
    format!("{:064x}{:064x}{heads}{body}", 32, l.len())
}
/// The company has agreed. What comes after another version than the one that stands is too late.
fn apply(app: &App, x: &Act) -> Result<Option<&'static str>> {
    let mut l = vec![];
    for v in x.contents.as_array().into_iter().flatten() { l.push((hash(&canon(v)), v)) }
    let company = load(app, &x.company).ok_or_else(|| anyhow!("unknown company"))?;
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    // All of it or none: a project does not open on a page that was refused.
    for (_, v) in &l {
        let ok = match s(v, "act").as_str() {
            // Another proposal may have opened the page in the meantime; the project is asked for all the same.
            "company.open" => company.state == "none" || company.state == "open" && l.len() == 2,
            "company.edit" | "company.close" | "subs.end" => company.state == "open" && company.version == s(v, "prev"),
            "project.open" => projects::load(app, &s(v, "project")).is_some_and(|p| p.stage == "draft" && p.company.as_deref() == Some(&x.company)) && (company.state == "open" || l.len() == 2),
            _ => projects::load(app, &s(v, "project")).is_some_and(|p| (p.stage == "on" || p.stage == "done" && s(v, "act") == "project.end") && p.version == s(v, "prev") && p.company.as_deref() == Some(&x.company)),
        };
        if !ok { return Ok(Some("stale")) }
    }
    for (h, v) in &l {
        match s(v, "act").as_str() {
            "company.open" if company.state == "open" => {}
            "company.open" | "company.edit" => { app.db.run(|c| c.execute("UPDATE companies SET name=?, about=?, price=?, version=?, state='open', at=CASE WHEN state='none' THEN ? ELSE at END WHERE address=?", params![s(v, "name"), s(v, "about"), v["price"].as_str(), h, now(), x.company]))?; }
            "company.close" => { app.db.run(|c| c.execute("UPDATE companies SET state='closed', version=? WHERE address=?", params![h, x.company]))?; ended(app, &x.company, None, "closed") }
            // The contract's own word ends the subscriptions; the reader is told by it.
            "subs.end" => {}
            "project.end" => { projects::settle(app, &s(v, "project"), h, "ended", v)?; ended(app, &x.company, Some(&s(v, "project")), "closed") }
            _ => projects::settle(app, &s(v, "project"), h, "on", v)?,
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn where_a_company_stands() {
        // The ledger of the company at 0x…01, as the standard's own CREATE2 has it.
        assert_eq!(create2("0x0000000000000000000000000000000000000001", &format!("{:064x}", 1), LEDGER_LOGIC).len(), 42);
        assert_eq!(encoded(&json!([{"to": "0x00000000000000000000000000000000000000aa", "data": "0x01020304"}])), format!("{:064x}{:064x}{:064x}{:064x}{:064x}{:064x}{:064x}01020304{}", 32, 1, 32, 0xaa, 0, 96, 4, "0".repeat(56)));
    }
}
