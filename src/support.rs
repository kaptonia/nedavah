//! Support: a plain USDC transfer from the reader's wallet to the author's address. The site is
//! never in between. What it does: says where to pay, and puts a name beside a payment when the
//! payer signs for it.
use crate::accounts::{ask, answer, card, notice};
use crate::db::now;
use crate::error::{self as err, Api};
use crate::identity::{self, Author};
use crate::resolve::clean;
use crate::web::{limit, Maybe, Me, Visitor, S};
use crate::{bindings, company, projects, App};
use akhuzan_market::crypto::{hex_decode, hex_encode};
use akhuzan_market::eth;
use axum::extract::{Path, Query, State};
use axum::{Extension, Json};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

pub const TRANSFER: &str = "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef";

fn month() -> String { crate::accounts::iso(now())[..7].to_string() }
pub fn is_enough(app: &App, root: &str) -> bool { app.db.run(|c| c.query_row("SELECT 1 FROM enough WHERE root=? AND month=?", [root, &month()], |_| Ok(())).optional()).ok().flatten().is_some() }
async fn say_enough(app: &App, me: &str, root: &str, on: bool) -> Api<Json<Value>> {
    if identity::root_of(app, me).as_deref() != Some(root) { return Err(err::forbidden("not the author")) }
    app.db.run(|c| if on { c.execute("INSERT OR REPLACE INTO enough VALUES(?,?,?)", params![root, month(), now()]) } else { c.execute("DELETE FROM enough WHERE root=?", [root]) })?;
    app.bus.say(format!("author:{root}"), "author", json!({"root": root}));
    bindings::tell_works(app, root);
    Ok(Json(json!({"enough": on})))
}
pub async fn enough(State(app): S, Me(a): Me, Path(r): Path<String>) -> Api<Json<Value>> { say_enough(&app, &a, &r.to_lowercase(), true).await }
pub async fn more(State(app): S, Me(a): Me, Path(r): Path<String>) -> Api<Json<Value>> { say_enough(&app, &a, &r.to_lowercase(), false).await }

#[derive(Deserialize)]
pub struct Pay { work: Option<String>, project: Option<String> }
/// Asked when the key is pressed, not when the page was drawn: the identity is read again, the
/// platform page is read again when the last reading is old, and only then is an address given.
pub async fn pay(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Path(root): Path<String>, Query(q): Query<Pay>) -> Api<Json<Value>> {
    limit(&app, &ip, "pay", 60)?;
    let p = match payable(&app, &root.to_lowercase(), q.work.as_deref(), q.project.as_deref()).await? { Ok(x) => x, Err(v) => return Ok(Json(v)) };
    let kept = match &p.company { Some(c) => company::retention(&app, c).await, None => None };
    Ok(Json(json!({"to": eth::checksum(&p.to), "since": p.since, "recent": p.recent, "name": p.name, "binding": p.binding, "company": p.company.as_deref().map(|c| company::brief(&app, c)), "retention": kept, "chains": app.chains.iter().map(|c| c.cfg.id).collect::<Vec<_>>()})))
}
/// Where the money goes: an author's own address, or the ledger of a company.
pub struct Payee { pub to: String, pub since: i64, pub recent: bool, pub name: Option<String>, pub binding: Value, pub company: Option<String> }
/// Whether this author, project or company can be paid now, and at which address: as just read,
/// or why not.
pub async fn payable(app: &Arc<App>, root: &str, work: Option<&str>, project: Option<&str>) -> Api<Result<Payee, Value>> {
    if !identity::is_root(root) { return Err(err::form("root")) }
    let of = match project { Some(p) => projects::load(app, p).filter(|p| p.root == root && p.stage != "draft").and_then(|p| p.company), None => company::load(app, root).map(|c| c.address) };
    if let Some(a) = of {
        if let Some(p) = project { let p = projects::load(app, p).filter(|p| p.hidden.is_none()).ok_or_else(|| err::missing("project"))?; if !p.open { return Ok(Err(json!({"no": "closed"}))) } if !bindings::joined(app, root) { return Ok(Err(json!({"no": "unverified"}))) } }
        let c = company::lately(app, &a, 5).await.map_err(|e| err::unread(e.to_string()))?;
        return Ok(match c.state.as_str() { "open" if c.taken_down() => Err(json!({"no": "closed"})), "open" => Ok(Payee { to: c.ledger, since: 0, recent: false, name: Some(c.name), binding: Value::Null, company: Some(c.address) }), "over" => Err(json!({"no": "over"})), _ => Err(json!({"no": "closed"})) })
    }
    if let Some(p) = project { match projects::load(app, p).filter(|p| p.root == root && p.hidden.is_none() && p.stage != "draft") { None => return Err(err::missing("project")), Some(p) if !p.open => return Ok(Err(json!({"no": "closed"}))), _ => {} } }
    let a = identity::lately(app, root, 5, 120).await.map_err(|e| err::unread(e.to_string()))?;
    if let Some(m) = &a.moved { return Ok(Err(json!({"no": "moved", "to": m}))) }
    // From a work's page: that work's account must be this author's. Where the platform gives
    // accounts no number a name may be somebody else's by now, so the work itself is read again,
    // and without a fresh answer no address is given.
    let work = match work {
        Some(w) => {
            if crate::works::source(app, w).is_some_and(|(by_name, _, at)| by_name && now() - at > 600) { match crate::works::reread(app, w).await { Ok(()) => {} Err(crate::resolve::Miss::Gone) => return Ok(Err(json!({"no": "unverified"}))), Err(_) => return Err(err::unread("the platform")) } }
            crate::works::source(app, w)
        }
        None => None,
    };
    let mut held = bindings::of_root(app, root);
    if let Some((_, b, _)) = &work { held.retain(|x| b.as_ref().is_some_and(|b| b.root == root && b.platform == x.platform && b.handle == x.handle)) } else { held.retain(|b| b.state == "ok") }
    for b in held.iter_mut() { if b.checked.is_none_or(|t| now() - t > 600) { if let Some(n) = bindings::check(app, &a, b).await { *b = n } } }
    let Some(b) = held.iter().find(|b| b.state == "ok") else { return Ok(Err(json!({"no": "unverified"}))) };
    let Some(p) = &a.payout else { return Ok(Err(json!({"no": "no-address"}))) };
    // Enough for the author is not enough for a project, which is closed on its own.
    if project.is_none() && is_enough(app, root) { return Ok(Err(json!({"no": "enough"}))) }
    Ok(Ok(Payee { to: p.address.clone(), since: p.since, recent: p.changed && now() - p.since < 7 * 86400, name: a.name.clone().or(b.display.clone()), binding: bindings::public(b), company: None }))
}

// ---------- putting a name beside a payment

struct Moved { log: i64, from: String, to: String, value: u128, block: u64, hash: String, time: i64 }

/// The USDC transfers in a settled or settling transaction. `None`: the node does not know it.
async fn transfers(app: &App, chain: u64, tx: &str) -> anyhow::Result<Option<Vec<Moved>>> {
    let c = app.chain(chain).ok_or_else(|| anyhow::anyhow!("chain"))?;
    let r = c.rpc.call("eth_getTransactionReceipt", json!([tx])).await?;
    if r.is_null() { return Ok(None) }
    if r["status"].as_str() != Some("0x1") { return Ok(Some(vec![])) }
    let hx = |v: &Value| v.as_str().and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok());
    let block = hx(&r["blockNumber"]).ok_or_else(|| anyhow::anyhow!("receipt"))?;
    let time = c.rpc.block_time(block).await?;
    let hash = r["blockHash"].as_str().unwrap_or("").to_string();
    Ok(Some(r["logs"].as_array().into_iter().flatten().filter_map(|l| {
        let t: Vec<&str> = l["topics"].as_array()?.iter().filter_map(Value::as_str).collect();
        if t.len() != 3 || t[0] != TRANSFER || l["address"].as_str()?.to_lowercase() != c.cfg.usdc { return None }
        let d = l["data"].as_str()?.trim_start_matches("0x");
        if d.len() != 64 || !d.starts_with(&"0".repeat(32)) { return None }
        let a = |x: &str| format!("0x{}", x[26..].to_lowercase());
        Some(Moved { log: hx(&l["logIndex"])? as i64, from: a(t[1]), to: a(t[2]), value: u128::from_str_radix(&d[32..], 16).ok()?, block, hash: hash.clone(), time })
    }).collect()))
}
/// Whether the address was the author's at that moment. The payment may be on another chain than
/// the identity, so moments are compared and never block numbers.
fn was_payout(app: &App, root: &str, a: &str, at: i64) -> bool {
    let t: Option<String> = app.db.run(|c| c.query_row("SELECT table_json FROM roots WHERE root=?", [root], |r| r.get(0)).optional()).ok().flatten().flatten();
    let Some(t) = t.and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return false };
    t["faces"].as_array().into_iter().flatten().filter(|f| f["kind"] == "key" && f["role"] == identity::ROLE_PAY && f["address"].as_str() == Some(a)).flat_map(|f| f["spans"].as_array().cloned().unwrap_or_default())
        .any(|s| s["since"]["blockTimestamp"].as_i64().is_some_and(|x| x <= at + 120) && s["until"]["blockTimestamp"].as_i64().is_none_or(|x| at <= x + 3600))
}

/// The same for whoever the payment is said to be for. A company's ledger is always the same one.
fn was_payee(app: &App, root: &str, project: Option<&projects::Project>, a: &str, at: i64) -> bool {
    let of = match project { Some(p) => p.company.clone(), None => Some(root.to_string()) };
    match of.and_then(|c| company::load(app, &c)) { Some(c) => c.ledger == a, None => was_payout(app, root, a, at) }
}

#[derive(Deserialize)]
pub struct Claim { chain: u64, tx: String, root: String, work: Option<String>, project: Option<String>, name: String, words: Option<String>, #[serde(default)] quiet: bool }
/// Who sees the name: everybody, or the author alone.
pub fn seen(quiet: bool) -> &'static str { if quiet { "author" } else { "public" } }
pub async fn challenge(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Json(q): Json<Claim>) -> Api<Json<Value>> {
    limit(&app, &ip, "claim", 30)?;
    let tx = q.tx.split(|c: char| !c.is_ascii_alphanumeric()).find(|s| s.len() == 66 && s.starts_with("0x") && hex_decode(&s[2..]).is_some()).ok_or_else(|| err::form("tx"))?.to_lowercase();
    let root = q.root.to_lowercase();
    let c = app.chain(q.chain).ok_or_else(|| err::form("chain"))?;
    let name = clean(&q.name, 30);
    if name.is_empty() { return Err(err::form("name")) }
    let words = clean(q.words.as_deref().unwrap_or(""), 140);
    let project = q.project.as_deref().and_then(|p| projects::load(&app, p)).filter(|p| p.root == root && p.hidden.is_none() && p.stage != "draft");
    let who = match company::title(&app, &root) { Some(n) => n, None => { let a: Author = identity::at_most(&app, &root, 60).await.map_err(|e| err::unread(e.to_string()))?; a.name.unwrap_or_default() } };
    let all = transfers(&app, q.chain, &tx).await.map_err(|e| err::unread(e.to_string()))?.ok_or_else(|| err::coded(404, "E_NO_TX"))?;
    let m = all.into_iter().find(|m| m.value > 0 && was_payee(&app, &root, project.as_ref(), &m.to, m.time)).ok_or_else(|| err::coded(422, "E_NOT_SUPPORT"))?;
    if app.db.run(|d| d.query_row("SELECT 1 FROM supports WHERE chain=? AND tx=? AND log_index=?", params![q.chain as i64, tx, m.log], |_| Ok(())).optional())?.is_some() { return Err(err::taken("claimed")) }
    let usdc = format!("{}.{:06}", m.value / 1_000_000, m.value % 1_000_000);
    let usdc = usdc.trim_end_matches('0').trim_end_matches('.').to_string();
    let (h, o) = (app.cfg.host().to_string(), app.cfg.origin.clone());
    let what = match (&project, q.quiet) { (None, false) => format!("Show the name \"{name}\" as a supporter of {who} ({root})."), (Some(p), false) => format!("Show the name \"{name}\" as a supporter of the project \"{}\" by {who} ({root}).", p.title), (None, true) => format!("Tell {who} ({root}), and nobody else, that this payment is from \"{name}\"."), (Some(p), true) => format!("Tell {who} ({root}), and nobody else, that this payment to the project \"{}\" is from \"{name}\".", p.title) };
    let data = json!({"root": root, "seen": seen(q.quiet), "project": project.as_ref().map(|p| &p.id), "work": q.work.filter(|_| project.is_none()).filter(|w| crate::works::author_of(&app, w).as_deref() == Some(&root)), "chain": q.chain, "tx": tx, "log": m.log, "block": m.block, "hash": m.hash, "time": m.time, "to": m.to, "value": m.value.to_string(), "name": name, "words": words});
    let (message, nonce) = ask(&app, &m.from, "support", Some(data), |n| format!("{h} asks you to confirm a payment you made:\n\n{what}{}\nPayment: {usdc} USDC on {}, transaction {tx}, log {}\n\nThis sends no transaction and moves no funds.\n\nURI: {o}\nChain ID: {}\nNonce: {n}\nExpires: {}", if words.is_empty() { String::new() } else { format!("\nWords: {words}") }, c.cfg.name_en, m.log, c.cfg.id, crate::accounts::iso(now() + 600)))?;
    Ok(Json(json!({"message": message, "nonce": nonce, "payer": m.from, "amount": m.value.to_string()})))
}

/// Whether `who` signed: an ordinary key by its signature, a contract wallet by asking it.
async fn signed(app: &App, chain: u64, who: &str, message: &str, signature: &str) -> Api<bool> {
    let mut sig = signature.trim_start_matches("0x").to_lowercase();
    if sig.len() > 16000 || hex_decode(&sig).is_none() { return Err(err::form("signature")) }
    if crate::accounts::signed_by(message, &format!("0x{sig}"), who) { return Ok(true) }
    if sig.ends_with(&"6492".repeat(16)) {
        // A wallet not yet deployed wraps its signature; one that has paid is deployed.
        let b = hex_decode(&sig[..sig.len() - 64]).unwrap_or_default();
        let n = |i: usize| b.get(i + 24..i + 32).map(|x| u64::from_be_bytes(x.try_into().unwrap_or_default()) as usize).unwrap_or(usize::MAX);
        let at = n(64);
        let len = if at < b.len() { n(at) } else { 0 };
        sig = b.get(at.saturating_add(32)..at.saturating_add(32).saturating_add(len)).map(hex_encode).unwrap_or_default();
    }
    let c = app.chain(chain).ok_or_else(|| err::form("chain"))?;
    if c.rpc.code(who).await.map_err(|e| err::unread(e.to_string()))?.is_empty() { return Ok(false) }
    let pad = (64 - sig.len() % 64) % 64;
    let data = format!("0x1626ba7e{}{:064x}{:064x}{sig}{}", hex_encode(&eth::personal_digest(message)), 64, sig.len() / 2, "0".repeat(pad));
    match c.rpc.call_once("eth_call", json!([{"to": who, "data": data}, "latest"])).await {
        Ok(v) => Ok(v.as_str().is_some_and(|s| s.starts_with("0x1626ba7e"))),
        Err(e) if e.to_string().contains("revert") => Ok(false),
        Err(e) => Err(err::unread(e.to_string())),
    }
}
#[derive(Deserialize)]
pub struct Signed { nonce: String, signature: String }
pub async fn claim(State(app): S, Maybe(me): Maybe, Json(q): Json<Signed>) -> Api<Json<Value>> {
    let (payer, message, d) = answer(&app, &q.nonce, "support")?;
    let d = d.unwrap_or_default();
    let chain = d["chain"].as_u64().unwrap_or(0);
    if !signed(&app, chain, &payer, &message, &q.signature).await? { return Err(err::coded(403, "E_SIGNATURE")) }
    // The site account goes with the name only when it is the payer, or when whoever is signed in
    // did the signing here.
    let account = me.or_else(|| app.db.run(|c| c.query_row("SELECT address FROM accounts WHERE address=?", [&payer], |r| r.get::<_, String>(0)).optional()).ok().flatten());
    let id = app.db.run(|c| { c.execute("INSERT INTO supports(project,seen,root,work,chain,tx,log_index,block,block_hash,time,payer,to_address,value,account,name,words,state,at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,'settling',?)",
        params![d["project"].as_str(), d["seen"].as_str().unwrap_or("public"), d["root"].as_str(), d["work"].as_str(), chain as i64, d["tx"].as_str(), d["log"].as_i64(), d["block"].as_i64(), d["hash"].as_str(), d["time"].as_i64(), payer, d["to"].as_str(), d["value"].as_str(), account, d["name"].as_str(), d["words"].as_str(), now()])?; Ok(c.last_insert_rowid()) }).map_err(|_| err::taken("claimed"))?;
    let root = d["root"].as_str().unwrap_or("").to_string();
    tell(&app, &root, d["work"].as_str());
    for h in company::hears(&app, &root, d["project"].as_str()) { notice(&app, &h, "support", json!({"name": d["name"], "words": d["words"], "value": d["value"], "work": d["work"], "project": d["project"], "firm": company::firm(&app, &root), "from": account})) }
    Ok(Json(json!({"id": id})))
}
/// A payment of a plan. The first carries the name its reader gave; each one for a project is
/// entered in that project's books.
pub struct Paid<'a> { pub plan: &'a str, pub chain: u64, pub root: &'a str, pub payer: &'a str, pub to: &'a str, pub work: Option<&'a str>, pub project: Option<&'a str>, pub account: &'a str, pub name: &'a str, pub words: &'a str, pub seen: &'a str }
/// `mark` is where the contract said so: the payment is the last one before it between the two.
pub async fn from_plan(app: &App, p: Paid<'_>, tx: &str, mark: i64, first: bool) -> anyhow::Result<()> {
    let l = transfers(app, p.chain, tx).await?.ok_or_else(|| anyhow::anyhow!("no receipt for {tx}"))?;
    let Some(m) = l.into_iter().filter(|m| m.from == p.payer && m.to == p.to && m.log < mark).max_by_key(|m| m.log) else { return Ok(()) };
    if p.project.is_some() { projects::signed(app, p.project, p.chain as i64, tx, m.log, &m.from, &m.value.to_string(), m.time) }
    if first && !p.name.is_empty() { let _ = app.db.run(|c| c.execute("INSERT OR IGNORE INTO supports(plan,project,seen,root,work,chain,tx,log_index,block,block_hash,time,payer,to_address,value,account,name,words,state,at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,'settling',?)", params![p.plan, p.project, p.seen, p.root, p.work, p.chain as i64, tx, m.log, m.block as i64, m.hash, m.time, p.payer, p.to, m.value.to_string(), p.account, p.name, p.words, now()])); }
    tell(app, p.root, p.work);
    Ok(())
}
fn tell(app: &App, root: &str, work: Option<&str>) { app.bus.say(format!("author:{root}"), "author", json!({"root": root})); if let Some(w) = work { app.bus.say(format!("work:{w}"), "work", json!({"id": w})) } }

/// The supporter takes the name off, or the author puts it away.
pub async fn hide(State(app): S, Me(a): Me, Path(id): Path<i64>) -> Api<Json<Value>> {
    let (root, work, who, payer): (String, Option<String>, Option<String>, String) = app.db.run(|c| c.query_row("SELECT root,work,account,payer FROM supports WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional())?.ok_or_else(|| err::missing("support"))?;
    if who.as_deref() != Some(&a) && payer != a && identity::root_of(&app, &a).as_deref() != Some(&root) && !company::is_member(&app, &root, &a) { return Err(err::forbidden("not yours")) }
    app.db.run(|c| c.execute("UPDATE supports SET state='hidden' WHERE id=?", [id]))?;
    tell(&app, &root, work.as_deref());
    Ok(Json(json!({})))
}

/// Once buried deep enough a payment is read once more: its block may have been replaced.
pub async fn settle(app: Arc<App>) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        let v: Vec<(i64, i64, String, i64, i64, String, Option<String>)> = app.db.run(|c| { let mut s = c.prepare("SELECT id,chain,tx,log_index,block,root,work FROM supports WHERE state='settling' ORDER BY id LIMIT 50")?; let r = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect(); r }).unwrap_or_default();
        let mut heads: HashMap<i64, u64> = HashMap::new();
        for (id, chain, tx, log, block, root, work) in v {
            let Some(c) = app.chain(chain as u64) else { continue };
            if let std::collections::hash_map::Entry::Vacant(e) = heads.entry(chain) { let Ok(h) = c.rpc.block_number().await else { continue }; e.insert(h); }
            if heads[&chain] < block as u64 + c.cfg.confirmations { continue }
            let Ok(got) = transfers(&app, chain as u64, &tx).await else { continue };
            let still = got.into_iter().flatten().find(|m| m.log == log || m.block != block as u64);
            let _ = app.db.run(|d| match &still { Some(m) => d.execute("UPDATE supports SET state='settled', block=?, block_hash=?, log_index=? WHERE id=?", params![m.block as i64, m.hash, m.log, id]), None => d.execute("DELETE FROM supports WHERE id=?", [id]) });
            if let Some(m) = &still { let p: Option<Option<String>> = app.db.run(|d| d.query_row("SELECT project FROM supports WHERE id=?", [id], |r| r.get(0)).optional()).ok().flatten(); projects::signed(&app, p.flatten().as_deref(), chain, &tx, m.log, &m.from, &m.value.to_string(), m.time) }
            tell(&app, &root, work.as_deref());
        }
    }
}

// ---------- who supports whom, by name

/// The names beside one work. A name given to the author alone is there for the author and for
/// whoever gave it. The lines this reader may take down are marked.
pub fn of_work(app: &App, w: &str, root: &str, me: Option<&str>) -> Vec<Value> {
    let own = me.is_some_and(|m| identity::root_of(app, m).as_deref() == Some(root));
    let ids: std::collections::HashSet<i64> = app.db.run(|c| { let mut s = c.prepare("SELECT id FROM supports WHERE work=?")?; let r = s.query_map([w], |r| r.get(0))?.collect(); r }).unwrap_or_default();
    let mut v: Vec<Value> = crate::backers::lines(app, "root=?1 AND project IS NULL", root).into_iter().filter(|x| ids.contains(&x.id)).filter_map(|x| {
        let mine = own || me.is_some_and(|m| x.who.as_deref() == Some(m) || x.payer == m);
        if x.quiet && !mine { return None }
        let mut v = json!({"id": x.id, "name": x.name, "words": x.words, "at": x.time, "settled": x.settled, "quiet": x.quiet, "value": x.value, "plan": x.plan.is_some(), "monthly": x.active, "mine": mine});
        if let Some(a) = &x.who { v["by"] = card(app, a) }
        Some(v)
    }).collect();
    v.reverse();
    v
}
pub fn names(app: &App, r: &str) -> Vec<String> { app.db.run(|c| { let mut s = c.prepare("SELECT DISTINCT account FROM supports WHERE root=? AND seen='public' AND state<>'hidden' AND account IS NOT NULL LIMIT 500")?; let v = s.query_map([r], |r| r.get(0))?.collect(); v }).unwrap_or_default() }
/// The authors an account publicly supports.
pub fn roots_of(app: &App, a: &str) -> Vec<String> {
    app.db.run(|c| { let mut s = c.prepare("SELECT s.root FROM supports s JOIN accounts a ON a.address=?1 AND a.supports_shown=1 WHERE s.account=?1 AND s.seen='public' AND s.state<>'hidden' GROUP BY s.root ORDER BY max(s.time) DESC LIMIT 200")?; let r = s.query_map([a], |r| r.get(0))?.collect(); r }).unwrap_or_default()
}
