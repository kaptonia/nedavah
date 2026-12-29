//! A project puts some of an author's own works under one purpose. What is paid to it goes to the
//! same address as everything else the author receives; the books here keep it apart.
use crate::db::now;
use crate::error::{self as err, Api};
use crate::resolve::clean;
use crate::support::{payable, TRANSFER};
use crate::web::{limit, Maybe, Me, Visitor, S};
use crate::{accounts, bindings, identity, monthly, works, App};
use akhuzan_market::crypto::{hex_encode, random};
use akhuzan_market::eth::parse_address;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::{Extension, Json};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub struct Project { pub id: String, pub root: String, pub title: String, about: String, purpose: String, cover: Option<String>, works: Vec<String>, pub price: Option<String>, pub open: bool, at: i64, pub hidden: Option<String> }
const COLS: &str = "id,root,title,about,purpose,cover,works,price,open,at,hidden";
fn row(r: &rusqlite::Row) -> rusqlite::Result<Project> { Ok(Project { id: r.get(0)?, root: r.get(1)?, title: r.get(2)?, about: r.get(3)?, purpose: r.get(4)?, cover: r.get(5)?, works: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(), price: r.get(7)?, open: r.get(8)?, at: r.get(9)?, hidden: r.get(10)? }) }
pub fn load(app: &App, id: &str) -> Option<Project> { app.db.run(|c| c.query_row(&format!("SELECT {COLS} FROM projects WHERE id=?"), [id], row).optional()).ok().flatten() }
/// A project is here while it is not taken down and its author is verified.
fn here(app: &App, p: &Project) -> bool { p.hidden.is_none() && bindings::joined(app, &p.root) }
pub fn title(app: &App, id: &str) -> Option<String> { load(app, id).filter(|p| here(app, p)).map(|p| p.title) }
fn say(app: &App, root: &str) { app.bus.say(format!("author:{root}"), "author", json!({"root": root})) }

/// What a list shows. Without a cover of its own a project wears that of its newest work.
fn brief(app: &App, p: &Project) -> Value {
    let cover = p.cover.as_ref().map(|c| format!("/avatars/{c}.jpg")).or_else(|| gathered(app, p).iter().find_map(|w| w["thumb"].as_str().or(w["picture"].as_str()).map(str::to_string)));
    json!({"id": p.id, "root": p.root, "title": p.title, "about": p.about, "purpose": p.purpose, "cover": cover, "own": p.cover, "price": p.price, "open": p.open, "at": p.at})
}
/// Its works, newest first; one that is no longer on the site, or no longer this author's, is left out.
fn gathered(app: &App, p: &Project) -> Vec<Value> {
    let mut m = works::cards(app, &p.works);
    let mut v: Vec<Value> = p.works.iter().filter_map(|w| m.remove(w)).filter(|w| w["root"] == p.root.as_str()).collect();
    v.sort_by_key(|w| std::cmp::Reverse(w["published"].as_i64().or(w["added"].as_i64())));
    v
}
pub fn brief_of(app: &App, id: &str) -> Option<Value> { load(app, id).filter(|p| here(app, p)).map(|p| brief(app, &p)) }
pub fn of_root(app: &App, root: &str) -> Vec<Value> {
    let v: Vec<Project> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM projects WHERE root=? AND hidden IS NULL ORDER BY open DESC, at DESC LIMIT 100"))?; let r = s.query_map([root], row)?.collect(); r }).unwrap_or_default();
    v.iter().filter(|p| here(app, p)).map(|p| { let mut x = brief(app, p); x["count"] = json!(gathered(app, p).len()); x }).collect()
}
/// Every project that takes support now, for the home page. In no order that means anything: the
/// page turns them round by the day.
pub async fn all(State(app): S, h: axum::http::HeaderMap) -> Api<axum::response::Response> {
    let v: Vec<Project> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM projects WHERE open=1 AND hidden IS NULL ORDER BY at DESC LIMIT 500"))?; let r = s.query_map([], row)?.collect(); r })?;
    Ok(works::tagged(&h, json!({"projects": v.iter().filter(|p| here(&app, p)).map(|p| { let mut x = brief(&app, p); x["count"] = json!(gathered(&app, p).len()); x["works"] = json!(p.works); x["author"] = works::face_of(&app, &p.root); x }).collect::<Vec<_>>()})))
}
/// The works of a project that are on the site.
pub fn works_of(app: &App, id: &str) -> Vec<Value> { load(app, id).filter(|p| here(app, p)).map(|p| gathered(app, &p)).unwrap_or_default() }
/// The projects a work belongs to.
pub fn of_work(app: &App, work: &str, root: &str) -> Vec<Value> {
    let v: Vec<Project> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM projects p WHERE root=? AND hidden IS NULL AND EXISTS(SELECT 1 FROM json_each(p.works) WHERE value=?) ORDER BY open DESC, at DESC LIMIT 5"))?; let r = s.query_map([root, work], row)?.collect(); r }).unwrap_or_default();
    v.iter().map(|p| brief(app, p)).collect()
}

pub async fn show(State(app): S, Maybe(me): Maybe, Path(id): Path<String>) -> Api<Json<Value>> {
    let p = load(&app, &id).filter(|p| p.hidden.as_deref() != Some("author")).ok_or_else(|| err::missing("project"))?;
    if let Some(rule) = &p.hidden { return Ok(Json(json!({"id": id, "hidden": rule}))) }
    if !here(&app, &p) { return Ok(Json(json!({"id": id, "hidden": "unverified"}))) }
    let own = me.as_deref().is_some_and(|m| identity::root_of(&app, m).as_deref() == Some(&p.root));
    let mut v = brief(&app, &p);
    v["works"] = json!(gathered(&app, &p));
    v["author"] = works::author_json(&app, &p.root);
    v["supporters"] = json!(crate::backers::of_project(&app, &id, &p.root, me.as_deref()));
    v["mine"] = json!(own);
    if own { v["money"] = money(&app, &id)? }
    Ok(Json(v))
}

// ---------- the author's side

#[derive(Deserialize)]
pub struct Write { title: String, #[serde(default)] about: String, #[serde(default)] purpose: String, cover: Option<String>, works: Vec<String>, price: Option<String> }
fn text(s: &str, most: usize) -> String { s.lines().map(|l| clean(l, most)).collect::<Vec<_>>().join("\n").trim().chars().take(most).collect() }
struct Clean { title: String, about: String, purpose: String, cover: Option<String>, works: String, price: Option<String> }
fn check(app: &App, root: &str, q: Write) -> Api<Clean> {
    let title = clean(&q.title, 40);
    if title.is_empty() { return Err(err::form("title")) }
    if q.works.len() > 100 { return Err(err::form("works")) }
    let mut w = vec![];
    for x in q.works { if works::author_of(app, &x).as_deref() != Some(root) { return Err(err::coded(403, "E_NOT_YOURS")) } if !w.contains(&x) { w.push(x) } }
    if let Some(c) = &q.cover { if app.db.run(|d| d.query_row("SELECT 1 FROM images WHERE sha=?", [c], |_| Ok(())).optional())?.is_none() { return Err(err::form("cover")) } }
    Ok(Clean { title, about: text(&q.about, 1000), purpose: text(&q.purpose, 300), cover: q.cover, works: json!(w).to_string(), price: monthly::priced(q.price)? })
}
fn author(app: &App, a: &str) -> Api<String> { identity::root_of(app, a).filter(|r| bindings::joined(app, r)).ok_or_else(|| err::coded(403, "E_NOT_AUTHOR")) }
fn own(app: &App, a: &str, id: &str) -> Api<Project> { let p = load(app, id).filter(|p| p.hidden.as_deref() != Some("author")).ok_or_else(|| err::missing("project"))?; if author(app, a)? != p.root { return Err(err::forbidden("not the author")) } Ok(p) }
pub async fn make(State(app): S, Me(a): Me, Json(q): Json<Write>) -> Api<Json<Value>> {
    limit(&app, &a, "project", 10)?;
    let root = author(&app, &a)?;
    let c = check(&app, &root, q)?;
    if app.db.run(|d| d.query_row("SELECT count(*) FROM projects WHERE root=? AND hidden IS NULL", [&root], |r| r.get::<_, i64>(0)))? >= 100 { return Err(err::form("too many")) }
    let id = hex_encode(&random::<8>()?);
    app.db.run(|d| d.execute("INSERT INTO projects(id,root,title,about,purpose,cover,works,price,open,at) VALUES(?,?,?,?,?,?,?,?,1,?)", params![id, root, c.title, c.about, c.purpose, c.cover, c.works, c.price, now()]))?;
    say(&app, &root);
    Ok(Json(json!({"id": id})))
}
pub async fn edit(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Write>) -> Api<Json<Value>> {
    limit(&app, &a, "project", 10)?;
    let p = own(&app, &a, &id)?;
    let c = check(&app, &p.root, q)?;
    app.db.run(|d| d.execute("UPDATE projects SET title=?,about=?,purpose=?,cover=?,works=?,price=? WHERE id=?", params![c.title, c.about, c.purpose, c.cover, c.works, c.price, id]))?;
    say(&app, &p.root);
    Ok(Json(json!({"id": id})))
}
#[derive(Deserialize)]
pub struct Turn { open: bool }
pub async fn turn(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Turn>) -> Api<Json<Value>> {
    let p = own(&app, &a, &id)?;
    app.db.run(|d| d.execute("UPDATE projects SET open=? WHERE id=?", params![q.open, id]))?;
    if !q.open { monthly::closed(&app, &id) }
    say(&app, &p.root);
    Ok(Json(json!({"open": q.open})))
}
pub async fn withdraw(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let p = own(&app, &a, &id)?;
    app.db.run(|d| d.execute("UPDATE projects SET hidden='author' WHERE id=? AND hidden IS NULL", [&id]))?;
    monthly::closed(&app, &id);
    say(&app, &p.root);
    Ok(Json(json!({})))
}
pub async fn cover(State(app): S, Me(a): Me, body: Bytes) -> Api<Json<Value>> {
    limit(&app, &a, "image", 20)?;
    author(&app, &a)?;
    Ok(Json(json!({"sha": accounts::picture_in(&app, &a, &body, 1280)?})))
}

// ---------- which payments were for which project

/// The reader's page says, before the payment, what it will be for. A payment by a known wallet
/// is told by its wallet, amount and address; one by code by its amount and address, once the
/// reader has said it is theirs, or some minutes after the page went quiet.
#[derive(Deserialize)]
pub struct Meant { chain: u64, value: String, payer: Option<String> }
pub async fn meant(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Path(id): Path<String>, Json(q): Json<Meant>) -> Api<Json<Value>> {
    limit(&app, &ip, "meant", 20)?;
    let p = load(&app, &id).filter(|p| here(&app, p)).ok_or_else(|| err::missing("project"))?;
    let to = match payable(&app, &p.root, None, Some(&id)).await? { Ok((a, _)) => a.payout.map(|x| x.address).unwrap_or_default(), Err(v) => return Ok(Json(v)) };
    let payer = q.payer.as_deref().map(|x| parse_address(x).ok_or_else(|| err::form("payer"))).transpose()?;
    let value: u128 = q.value.parse().ok().filter(|v| *v > 0).ok_or_else(|| err::form("value"))?;
    let c = app.chain(q.chain).ok_or_else(|| err::form("chain"))?;
    let next = c.rpc.block_number().await.map_err(|e| err::unread(e.to_string()))?;
    let key = hex_encode(&random::<16>()?);
    let (t, by_code) = (now(), payer.is_none());
    app.db.run(|d| d.execute("INSERT INTO meant(id,project,chain,to_address,value,payer,nots,next,after,until) VALUES(?,?,?,?,?,?,'[]',?,?,?)", params![key, id, q.chain as i64, to, value.to_string(), payer, next as i64, if by_code { t + 600 } else { t }, t + if by_code { 3600 } else { 6 * 3600 }]))?;
    Ok(Json(json!({"id": key})))
}
#[derive(Deserialize)]
pub struct Told { payer: Option<String>, not: Option<String> }
pub async fn told(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Path(key): Path<String>, Json(q): Json<Told>) -> Api<Json<Value>> {
    limit(&app, &ip, "meant", 60)?;
    if let Some(p) = &q.payer { let p = parse_address(p).ok_or_else(|| err::form("payer"))?; app.db.run(|d| d.execute("UPDATE meant SET payer=?, after=0 WHERE id=? AND payer IS NULL", [&p, &key]))?; }
    if let Some(n) = q.not.filter(|n| n.len() == 66) { app.db.run(|d| d.execute("UPDATE meant SET nots=json_insert(nots,'$[#]',?) WHERE id=? AND json_array_length(nots)<20", [&n.to_lowercase(), &key]))?; }
    Ok(Json(json!({})))
}
pub async fn unmeant(State(app): S, Path(key): Path<String>) -> Api<Json<Value>> { app.db.run(|d| d.execute("DELETE FROM meant WHERE id=?", [&key]))?; Ok(Json(json!({}))) }

struct Open { id: String, project: String, chain: u64, to: String, value: String, payer: Option<String>, nots: Vec<String>, next: u64, until: i64 }
/// Looks on the chain for the payments that were announced.
pub async fn books(app: Arc<App>) {
    let pad = |a: &str| format!("0x{:0>64}", a.trim_start_matches("0x"));
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(if app.cfg.sample { 2 } else { 20 })).await;
        let v: Vec<Open> = app.db.run(|c| { let mut s = c.prepare("SELECT id,project,chain,to_address,value,payer,nots,next,until FROM meant WHERE after<=? ORDER BY until LIMIT 200")?; let r = s.query_map([now()], |r| Ok(Open { id: r.get(0)?, project: r.get(1)?, chain: r.get::<_, i64>(2)? as u64, to: r.get(3)?, value: r.get(4)?, payer: r.get(5)?, nots: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(), next: r.get::<_, i64>(7)? as u64, until: r.get(8)? }))?.collect(); r }).unwrap_or_default();
        let mut heads = std::collections::HashMap::new();
        for m in v {
            let Some(c) = app.chain(m.chain) else { continue };
            if let std::collections::hash_map::Entry::Vacant(e) = heads.entry(m.chain) { let Ok(h) = c.rpc.block_number().await else { continue }; e.insert(h.saturating_sub(c.cfg.confirmations)); }
            let upto = heads[&m.chain];
            if upto < m.next { continue }
            let f = json!({"address": c.cfg.usdc, "topics": [TRANSFER, m.payer.as_deref().map(pad), pad(&m.to)]});
            let Ok(l) = c.logs.logs(&c.rpc, &f, m.next, upto).await else { continue };
            let hx = |v: &Value| v.as_str().and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok());
            let mut done = false;
            for x in &l {
                let (Some(tx), Some(n), Some(b), Some(d)) = (x["transactionHash"].as_str().map(str::to_lowercase), hx(&x["logIndex"]), hx(&x["blockNumber"]), x["data"].as_str()) else { continue };
                if u128::from_str_radix(d.trim_start_matches("0x"), 16).ok().map(|v| v.to_string()).as_deref() != Some(&m.value) || m.nots.contains(&tx) { continue }
                let from = x["topics"][1].as_str().map(|t| format!("0x{}", t[26..].to_lowercase())).unwrap_or_default();
                let Ok(at) = c.rpc.block_time(b).await else { continue };
                if enter(&app, &m.project, m.chain, &tx, n as i64, &from, &m.value, at) { done = true; break }
            }
            let _ = app.db.run(|d| if done || now() > m.until { d.execute("DELETE FROM meant WHERE id=?", [&m.id]) } else { d.execute("UPDATE meant SET next=? WHERE id=?", params![upto as i64 + 1, m.id]) });
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn enter(app: &App, project: &str, chain: u64, tx: &str, log: i64, from: &str, value: &str, at: i64) -> bool {
    // What the payer has signed for stands before what a page said.
    let n = app.db.run(|c| c.execute("INSERT OR IGNORE INTO paid(chain,tx,log_index,project,payer,value,time) SELECT ?1,?2,?3,?4,?5,?6,?7 WHERE NOT EXISTS(SELECT 1 FROM supports WHERE chain=?1 AND tx=?2 AND log_index=?3 AND project IS NOT ?4)", params![chain as i64, tx, log, project, from, value, at])).unwrap_or(0);
    if n > 0 { if let Some(p) = load(app, project) { say(app, &p.root) } }
    n > 0
}
/// A signed payment has settled: its signer says what it was for.
pub fn signed(app: &App, project: Option<&str>, chain: i64, tx: &str, log: i64, from: &str, value: &str, at: i64) {
    let _ = app.db.run(|c| match project {
        Some(p) => c.execute("INSERT INTO paid(chain,tx,log_index,project,payer,value,time) VALUES(?,?,?,?,?,?,?) ON CONFLICT(chain,tx,log_index) DO UPDATE SET project=excluded.project", params![chain, tx, log, p, from, value, at]),
        None => c.execute("DELETE FROM paid WHERE chain=? AND tx=? AND log_index=?", params![chain, tx, log]),
    });
}
/// For the author only: every payment to the project, and their sum.
fn money(app: &App, id: &str) -> Api<Value> {
    let v: Vec<Value> = app.db.run(|c| { let mut s = c.prepare("SELECT p.chain,p.tx,p.payer,p.value,p.time,coalesce((SELECT name FROM supports s WHERE s.chain=p.chain AND s.tx=p.tx AND s.log_index=p.log_index AND s.state<>'hidden'),(SELECT s.name FROM charges c JOIN supports s ON s.plan=c.sub AND s.state<>'hidden' WHERE c.tx=p.tx)),EXISTS(SELECT 1 FROM charges c WHERE c.tx=p.tx) FROM paid p WHERE p.project=? ORDER BY p.time DESC")?; let r = s.query_map([id], |r| Ok(json!({"chain": r.get::<_, i64>(0)?, "tx": r.get::<_, String>(1)?, "payer": r.get::<_, String>(2)?, "value": r.get::<_, String>(3)?, "at": r.get::<_, i64>(4)?, "name": r.get::<_, Option<String>>(5)?, "monthly": r.get::<_, bool>(6)?})))?.collect(); r })?;
    let sum: u128 = v.iter().filter_map(|x| x["value"].as_str()?.parse::<u128>().ok()).sum();
    Ok(json!({"sum": sum.to_string(), "count": v.len(), "list": v.into_iter().take(200).collect::<Vec<_>>()}))
}
