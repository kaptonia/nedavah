//! Who is in a company, among the people here. The company's contract says which addresses hold
//! seats and which it has appointed; an address is somebody's when it is their account, when
//! their Zikaron identity names it, or when it has signed for their account. That somebody holds
//! a share is theirs to tell: they are asked once, and only a yes puts them on the page.
use crate::accounts::{self, notice, signed_by};
use crate::company::{ask, chain, open, real, say, sel, standing, title, word_num};
use crate::db::now;
use crate::error::{self as err, Api};
use crate::identity::{self, Author};
use crate::web::{limit, Me, S};
use crate::{bindings, works, App};
use akhuzan_market::crypto::hex_encode;
use akhuzan_market::eth::{checksum, keccak256, parse_address};
use anyhow::{bail, Result};
use axum::extract::{Path, State};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

// ---------- the company's side: its seats and its managers, as last read

/// Reads the holders the contract lists and the managers it has appointed and not dismissed.
pub async fn roll(app: &App, a: &str) -> Result<()> {
    let c = chain(app);
    let h = ask(c, a, sel("holders()"), "latest").await?;
    let word = |i: usize| h.get(i * 64..i * 64 + 64);
    let n = word(1).map(word_num).unwrap_or(u128::MAX);
    if n > 10_000 || h.len() != (2 + n as usize) * 64 { bail!("holders of {a}: {} digits", h.len()) }
    let mut all: BTreeMap<String, &str> = BTreeMap::new();
    let head = c.rpc.block_number().await?;
    let named = format!("0x{}", hex_encode(&keccak256(b"Appointed(address,uint32,string[])")));
    let l = c.logs.logs(&c.rpc, &json!({"address": a, "topics": [named]}), c.cfg.registry_from, head).await?;
    let l: BTreeSet<String> = l.iter().filter_map(|x| x["topics"][1].as_str()).map(identity::addr).collect();
    for m in l { if standing(app, a, &m).await? == Some("manager") { all.insert(m, "manager"); } }
    for i in 0..n as usize { if let Some(w) = word(2 + i) { all.insert(format!("0x{}", &w[24..]), "holder"); } }
    app.db.tx(|t| -> rusqlite::Result<()> {
        t.execute("DELETE FROM seats WHERE company=?", [a])?;
        for (who, role) in &all { t.execute("INSERT INTO seats(company,address,role) VALUES(?,?,?)", params![a, who, role])?; }
        Ok(())
    })?;
    Ok(())
}

// ---------- the people's side

/// A person is their identity when they are an author here, and otherwise their account.
fn who_of(app: &App, account: &str) -> String {
    let Some(root) = identity::root_of(app, account).filter(|r| bindings::joined(app, r)) else { return account.to_string() };
    // What was said before they became an author still stands.
    let _ = app.db.run(|c| { c.execute("UPDATE OR IGNORE memberships SET who=? WHERE who=?", [&root, account])?; c.execute("DELETE FROM memberships WHERE who=?", [account]) });
    root
}
fn accounts_of(app: &App, who: &str) -> Vec<String> { match identity::kept(app, who) { Some(a) if !a.0.here.is_empty() => a.0.here, _ => vec![who.to_string()] } }
fn wallets(app: &App, account: &str) -> Vec<String> { app.db.run(|c| { let mut s = c.prepare("SELECT address FROM wallets WHERE account=? ORDER BY at")?; let r = s.query_map([account], |r| r.get(0))?.collect(); r }).unwrap_or_default() }
/// Every address that is theirs, as far as can be proved.
fn addresses(app: &App, who: &str) -> BTreeSet<String> {
    let mut v = BTreeSet::new();
    for a in accounts_of(app, who) {
        v.extend(wallets(app, &a));
        if let Some(i) = identity::root_of(app, &a).and_then(|r| identity::kept(app, &r)) { v.extend(i.0.seats.into_iter().map(|x| x.1)) }
        v.insert(a);
    }
    v
}
/// Has a name here: an author with a verified account, or an account with a handle.
fn named(app: &App, who: &str) -> bool {
    bindings::joined(app, who) || app.db.run(|c| c.query_row("SELECT 1 FROM accounts WHERE address=? AND handle IS NOT NULL AND suspended=0", [who], |_| Ok(())).optional()).ok().flatten().is_some()
}
/// Looks for the people here among the seats of the companies that have a page, and asks those
/// who have not been asked. Everything is at hand: the chain is not read.
pub fn seek(app: &App) {
    if !app.cfg.companies { return }
    let of: BTreeMap<String, String> = app.db.run(|c| { let mut s = c.prepare("SELECT author_json FROM roots WHERE author_json LIKE '%chelek-%'")?; let r = s.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>(); r }).unwrap_or_default()
        .iter().filter_map(|j| serde_json::from_str::<Author>(j).ok()).filter(|a| a.moved.is_none()).flat_map(|a| { let one = a.here.first().cloned(); a.seats.into_iter().filter_map(move |s| Some((s.1, one.clone()?))) }).collect();
    let l: Vec<(String, String, String)> = app.db.run(|c| { let mut s = c.prepare("SELECT s.company,s.address,s.role FROM seats s JOIN companies c ON c.address=s.company WHERE c.state='open' AND c.hidden IS NULL ORDER BY s.role")?; let r = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect(); r }).unwrap_or_default();
    for (company, address, role) in l {
        let mut v: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT address FROM accounts WHERE address=?1 UNION SELECT account FROM wallets WHERE address=?1")?; let r = s.query_map([&address], |r| r.get(0))?.collect(); r }).unwrap_or_default();
        v.extend(of.get(&address).cloned());
        for w in v.iter().map(|a| who_of(app, a)).collect::<BTreeSet<_>>() {
            if !named(app, &w) { continue }
            let new = app.db.run(|c| c.execute("INSERT OR IGNORE INTO memberships(who,company,role,state,shown,listed,at,checked_at) VALUES(?1,?2,?3,'ok',0,NULL,?4,?4)", params![w, company, role, now()])).unwrap_or(0) > 0;
            if new { for a in accounts_of(app, &w) { notice(app, &a, "seat", json!({"company": company, "name": title(app, &company), "role": role})) } }
        }
    }
}
/// Asks the company about every address of theirs.
async fn hold(app: &App, who: &str, a: &str) -> Result<Option<&'static str>> {
    let mut got = None;
    for w in &addresses(app, who) { match standing(app, a, w).await? { Some("holder") => { got = Some("holder"); break } Some(x) => got = Some(x), None => {} } }
    app.db.run(|c| match got { Some(r) => c.execute("UPDATE memberships SET role=?, state='ok', checked_at=? WHERE who=? AND company=? AND state<>'left'", params![r, now(), who, a]), None => c.execute("UPDATE memberships SET state='gone', checked_at=? WHERE who=? AND company=? AND state<>'left'", params![now(), who, a]) })?;
    Ok(got)
}
/// Once a day, and the sample more often: whether they still hold what they held.
pub async fn check(app: &App, old: i64) {
    let m: Vec<(String, String, String)> = app.db.run(|c| { let mut s = c.prepare("SELECT who,company,state FROM memberships WHERE checked_at<? AND state<>'left' ORDER BY checked_at LIMIT 20")?; let r = s.query_map([old], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect(); r }).unwrap_or_default();
    for (w, c, was) in m { if let Ok(got) = hold(app, &w, &c).await { if got.is_some() != (was == "ok") { say(app, &w); say(app, &c) } } }
}

/// The accounts here of everybody in it, whether or not the page names them.
pub fn people(app: &App, a: &str) -> Vec<String> { crew(app, a, false) }
/// Those of them who have taken it up here: whom its news is told to.
pub fn told(app: &App, a: &str) -> Vec<String> { crew(app, a, true) }
fn crew(app: &App, a: &str, answered: bool) -> Vec<String> {
    let v: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT who FROM memberships WHERE company=? AND state='ok' AND (listed IS NOT NULL OR ?=0)")?; let r = s.query_map(params![a, answered], |r| r.get(0))?.collect(); r }).unwrap_or_default();
    v.iter().flat_map(|w| accounts_of(app, w)).collect::<BTreeSet<_>>().into_iter().collect()
}
pub fn is_member(app: &App, a: &str, account: &str) -> bool { people(app, a).iter().any(|x| x == account) }

/// Those who agreed to be named, holders first. `whole`: with their words and latest works.
pub fn listed(app: &App, a: &str, whole: bool) -> Vec<Value> {
    let v: Vec<(String, String)> = app.db.run(|c| { let mut s = c.prepare("SELECT who,role FROM memberships WHERE company=? AND state='ok' AND listed=1 ORDER BY role, at")?; let r = s.query_map([a], |r| Ok((r.get(0)?, r.get(1)?)))?.collect(); r }).unwrap_or_default();
    v.into_iter().filter(|(w, _)| named(app, w)).map(|(w, role)| {
        let author = bindings::joined(app, &w);
        let account = accounts_of(app, &w).into_iter().next().unwrap_or_default();
        let card = accounts::card(app, &account);
        let mut v = if author { let mut f = works::face_of(app, &w); f["handle"] = card["handle"].clone(); f["address"] = json!(account); f } else { card };
        v["role"] = json!(role);
        if whole { v["bio"] = json!(works::bio(app, &account)); if author { v["works"] = json!(works::latest(app, &w, 3)) } }
        v
    }).collect()
}
/// The one company shown beside a name.
pub fn beside(app: &App, who: &str) -> Option<Value> {
    app.db.run(|c| c.query_row("SELECT company,role FROM memberships WHERE who=? AND state='ok' AND shown=1", [who], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).optional()).ok().flatten().map(|(a, role)| json!({"address": a, "name": title(app, &a), "price": open(app, &a).filter(|c| c.state == "open").and_then(|c| c.price), "role": role}))
}
/// Whether this account has yet to say if the page may name them.
pub fn asked(app: &App, account: &str, company: &str) -> bool { let w = who_of(app, account); app.db.run(|c| c.query_row("SELECT 1 FROM memberships WHERE who=? AND company=? AND state='ok' AND listed IS NULL", [w.as_str(), company], |_| Ok(())).optional()).ok().flatten().is_some() }

// ---------- 我的公司

fn address(t: &str) -> Api<String> { parse_address(t.trim()).ok_or_else(|| err::form("address")) }
fn me_of(app: &App, a: &str) -> Api<String> { let w = who_of(app, a); if named(app, &w) { Ok(w) } else { Err(err::coded(409, "E_HANDLE")) } }
pub async fn mine(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    seek(&app);
    let who = who_of(&app, &a);
    let l: Vec<Value> = app.db.run(|c| { let mut s = c.prepare("SELECT company,role,state,shown,listed FROM memberships WHERE who=? AND state<>'left' ORDER BY listed IS NOT NULL, at")?; let r = s.query_map([&who], |r| Ok(json!({"address": r.get::<_, String>(0)?, "role": r.get::<_, String>(1)?, "state": r.get::<_, String>(2)?, "shown": r.get::<_, bool>(3)?, "listed": r.get::<_, Option<bool>>(4)?})))?.collect(); r })?;
    let l: Vec<Value> = l.into_iter().map(|mut v| { let c = v["address"].as_str().unwrap_or("").to_string(); v["name"] = json!(title(&app, &c)); v["open"] = json!(open(&app, &c).is_some()); v }).collect();
    Ok(Json(json!({"companies": l, "named": named(&app, &who), "wallets": wallets(&app, &a), "acts": crate::company::acts_by(&app, &a)})))
}
/// By hand: a company found by its address. Whoever does this means to be named.
pub async fn join(State(app): S, Me(a): Me, Path(t): Path<String>) -> Api<Json<Value>> {
    limit(&app, &a, "company", 12)?;
    let (who, t) = (me_of(&app, &a)?, address(&t)?);
    let root = identity::root_of(&app, &a);
    if let Some(r) = &root { identity::at_most(&app, r, 5).await.map_err(|e| err::unread(e.to_string()))?; }
    real(&app, &t).await.map_err(|e| err::unread(e.to_string()))?.ok_or_else(|| err::coded(404, "E_NO_COMPANY"))?;
    let fresh = app.db.run(|c| c.query_row("SELECT 1 FROM memberships WHERE who=? AND company=? AND state='ok'", [&who, &t], |_| Ok(())).optional())?.is_none();
    app.db.run(|c| c.execute("INSERT INTO memberships(who,company,role,state,shown,listed,at,checked_at) VALUES(?1,?2,'','gone',NOT EXISTS(SELECT 1 FROM memberships WHERE who=?1 AND shown=1),1,?3,?3) ON CONFLICT DO UPDATE SET state=CASE WHEN state='left' THEN 'gone' ELSE state END, listed=1, shown=excluded.shown OR shown", params![who, t, now()]))?;
    let mut got = hold(&app, &who, &t).await.map_err(|e| err::unread(e.to_string()))?;
    // Signed in a moment ago, perhaps: the identity is read once more before anybody is refused.
    if let (None, Some(r)) = (got, &root) { tokio::time::sleep(Duration::from_secs(2)).await; identity::refresh(&app, r).await.map_err(|e| err::unread(e.to_string()))?; got = hold(&app, &who, &t).await.map_err(|e| err::unread(e.to_string()))?; }
    if got.is_none() { if fresh { app.db.run(|c| c.execute("DELETE FROM memberships WHERE who=? AND company=?", [&who, &t]))?; } return Err(err::coded(403, "E_NOT_MEMBER")) }
    say(&app, &who); say(&app, &t);
    mine(State(app), Me(a)).await
}
#[derive(Deserialize)]
pub struct Shown { company: Option<String> }
pub async fn shown(State(app): S, Me(a): Me, Json(q): Json<Shown>) -> Api<Json<Value>> {
    let who = me_of(&app, &a)?;
    app.db.run(|c| c.execute("UPDATE memberships SET shown=coalesce(company=? AND state='ok',0) WHERE who=?", params![q.company, who]))?;
    say(&app, &who);
    mine(State(app), Me(a)).await
}
#[derive(Deserialize)]
pub struct Listed { listed: bool }
pub async fn list(State(app): S, Me(a): Me, Path(t): Path<String>, Json(q): Json<Listed>) -> Api<Json<Value>> {
    let (who, t) = (me_of(&app, &a)?, address(&t)?);
    if app.db.run(|c| c.execute("UPDATE memberships SET listed=? WHERE who=? AND company=? AND state='ok'", params![q.listed, who, t]))? == 0 { return Err(err::coded(403, "E_NOT_MEMBER")) }
    say(&app, &t);
    mine(State(app), Me(a)).await
}
/// Kept as a word of theirs, so that they are not asked again.
pub async fn part(State(app): S, Me(a): Me, Path(t): Path<String>) -> Api<Json<Value>> {
    let (who, t) = (me_of(&app, &a)?, address(&t)?);
    app.db.run(|c| c.execute("UPDATE memberships SET state='left', listed=0, shown=0 WHERE who=? AND company=?", [&who, &t]))?;
    say(&app, &who); say(&app, &t);
    mine(State(app), Me(a)).await
}

#[derive(Deserialize)]
pub struct Wallet { address: Option<String>, nonce: Option<String>, signature: Option<String> }
/// A wallet signs that it is this account's. First the text to sign, then the signature.
pub async fn wallet(State(app): S, Me(a): Me, Json(q): Json<Wallet>) -> Api<Json<Value>> {
    limit(&app, &a, "wallet", 20)?;
    me_of(&app, &a)?;
    let (Some(n), Some(s)) = (&q.nonce, &q.signature) else {
        let w = address(q.address.as_deref().unwrap_or(""))?;
        if wallets(&app, &a).len() >= 10 { return Err(err::coded(409, "E_WALLETS_FULL")) }
        let (message, nonce) = accounts::ask(&app, &w, "wallet", Some(json!({"account": a})), |n| format!("{}: this wallet belongs to the account\n{}\n\nWallet: {}\n\nNedavah uses this only to check whether the wallet holds seats in a company. It sends no transaction and moves no funds.\n\nNonce: {n}\nIssued At: {}", app.cfg.host(), checksum(&a), checksum(&w), accounts::iso(now())))?;
        return Ok(Json(json!({"message": message, "nonce": nonce})))
    };
    let (w, message, d) = accounts::answer(&app, n, "wallet")?;
    if d.as_ref().and_then(|d| d["account"].as_str()) != Some(&a) || !signed_by(&message, s, &w) { return Err(err::coded(403, "E_SIGNATURE")) }
    app.db.run(|c| c.execute("INSERT OR IGNORE INTO wallets(account,address,at) VALUES(?,?,?)", params![a, w, now()]))?;
    mine(State(app), Me(a)).await
}
pub async fn unwallet(State(app): S, Me(a): Me, Path(w): Path<String>) -> Api<Json<Value>> {
    app.db.run(|c| c.execute("DELETE FROM wallets WHERE account=? AND address=?", params![a, w.to_lowercase()]))?;
    // What rested on it alone falls at once.
    let who = who_of(&app, &a);
    let l: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT company FROM memberships WHERE who=? AND state='ok'")?; let r = s.query_map([&who], |r| r.get(0))?.collect(); r })?;
    for t in l { hold(&app, &who, &t).await.map_err(|e| err::unread(e.to_string()))?; say(&app, &t); }
    say(&app, &who);
    mine(State(app), Me(a)).await
}
/// Reads a company's seats anew and asks whoever is newly found.
pub async fn lately(app: &Arc<App>, a: &str) { match roll(app, a).await { Ok(()) => seek(app), Err(e) => tracing::warn!("seats of {a}: {e:#}") } }
/// Apart from the watch on proposals, which must not wait for this. Who holds what, and where a
/// company's ledger is, once a day; the sample more often.
pub async fn run(app: Arc<App>) {
    loop {
        let old = now() - if app.cfg.sample { 10 } else { 86400 };
        check(&app, old).await;
        let v: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT address FROM companies c WHERE state='open' AND (read_at<? OR NOT EXISTS(SELECT 1 FROM seats s WHERE s.company=c.address)) ORDER BY read_at LIMIT 20")?; let r = s.query_map([old], |r| r.get(0))?.collect(); r }).unwrap_or_default();
        for a in v { let _ = crate::company::lately(&app, &a, 5).await; if let Err(e) = roll(&app, &a).await { tracing::warn!("seats of {a}: {e:#}") } }
        seek(&app);
        tokio::time::sleep(Duration::from_secs(if app.cfg.sample { 5 } else { 600 })).await;
    }
}
