//! A project puts some of an author's own works under one purpose. What is paid to it goes to the
//! same address as everything else the author receives, or, when a company has agreed to it, to
//! that company's ledger; the books here keep it apart.
use crate::db::now;
use crate::error::{self as err, Api};
use crate::resolve::clean;
use crate::support::{payable, TRANSFER};
use crate::web::{limit, Maybe, Me, Visitor, S};
use crate::{bindings, company, identity, monthly, works, App};
use akhuzan_market::crypto::{hex_encode, random};
use akhuzan_market::eth::parse_address;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::{Extension, Json};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub struct Project { pub id: String, pub root: String, pub title: String, pub about: String, pub purpose: String, cover: Option<String>, works: Vec<String>, pub price: Option<String>, pub open: bool, at: i64, pub hidden: Option<String>, pub company: Option<String>, /// `draft` until the company has agreed; `done` ended by its author, `ended` by the company.
    pub stage: String, pub version: String }
const COLS: &str = "id,root,title,about,purpose,cover,works,price,open,at,hidden,company,stage,version";
fn row(r: &rusqlite::Row) -> rusqlite::Result<Project> { Ok(Project { id: r.get(0)?, root: r.get(1)?, title: r.get(2)?, about: r.get(3)?, purpose: r.get(4)?, cover: r.get(5)?, works: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(), price: r.get(7)?, open: r.get(8)?, at: r.get(9)?, hidden: r.get(10)?, company: r.get(11)?, stage: r.get(12)?, version: r.get(13)? }) }
pub fn load(app: &App, id: &str) -> Option<Project> { app.db.run(|c| c.query_row(&format!("SELECT {COLS} FROM projects WHERE id=?"), [id], row).optional()).ok().flatten() }
/// A project is here while it is no draft, not taken down and its author is verified.
fn here(app: &App, p: &Project) -> bool { p.stage != "draft" && p.hidden.is_none() && bindings::joined(app, &p.root) }
pub fn title(app: &App, id: &str) -> Option<String> { load(app, id).filter(|p| here(app, p)).map(|p| p.title) }
fn say(app: &App, root: &str) { app.bus.say(format!("author:{root}"), "author", json!({"root": root})) }
fn tell(app: &App, p: &Project) { say(app, &p.root); if let Some(c) = &p.company { say(app, c) } }

/// What a list shows. Without a cover of its own a project wears that of its newest work.
fn brief(app: &App, p: &Project) -> Value {
    let cover = p.cover.as_ref().map(|c| format!("/avatars/{c}.jpg")).or_else(|| gathered(app, p).iter().find_map(|w| w["thumb"].as_str().or(w["picture"].as_str()).map(str::to_string)));
    json!({"id": p.id, "root": p.root, "title": p.title, "about": p.about, "purpose": p.purpose, "cover": cover, "own": p.cover, "price": p.price, "open": p.open, "at": p.at, "stage": p.stage, "company": p.company.as_deref().map(|c| if p.stage == "draft" { company::brief(app, c) } else { company::crewed(app, c) })})
}
/// Its works, newest first; one that is no longer on the site, or no longer this author's, is left out.
fn gathered(app: &App, p: &Project) -> Vec<Value> {
    let mut m = works::cards(app, &p.works);
    let mut v: Vec<Value> = p.works.iter().filter_map(|w| m.remove(w)).filter(|w| w["root"] == p.root.as_str()).collect();
    v.sort_by_key(|w| std::cmp::Reverse(w["published"].as_i64().or(w["added"].as_i64())));
    v
}
pub fn size(app: &App, id: &str) -> usize { load(app, id).map_or(0, |p| gathered(app, &p).len()) }
pub fn brief_of(app: &App, id: &str) -> Option<Value> { load(app, id).filter(|p| here(app, p)).map(|p| brief(app, &p)) }
/// `own` is for the author: with the drafts a company has yet to agree to.
pub fn of_root(app: &App, root: &str, own: bool) -> Vec<Value> {
    let v: Vec<Project> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM projects WHERE root=? AND hidden IS NULL ORDER BY open DESC, at DESC LIMIT 100"))?; let r = s.query_map([root], row)?.collect(); r }).unwrap_or_default();
    v.iter().filter(|p| here(app, p) || own && p.stage == "draft").map(|p| { let mut x = brief(app, p); x["count"] = json!(gathered(app, p).len()); if p.stage == "draft" { x["act"] = json!(company::act_of(app, &p.id)) } x }).collect()
}
/// The projects a company agreed to, those that ended among them.
pub fn of_company(app: &App, a: &str) -> Vec<String> { app.db.run(|c| { let mut s = c.prepare("SELECT id FROM projects WHERE company=? AND stage<>'draft' ORDER BY open DESC, at DESC LIMIT 200")?; let r = s.query_map([a], |r| r.get(0))?.collect(); r }).unwrap_or_default() }
pub fn shown_of_company(app: &App, a: &str) -> Vec<Value> { of_company(app, a).iter().filter_map(|i| load(app, i)).filter(|p| here(app, p)).map(|p| { let mut x = brief(app, &p); x["count"] = json!(gathered(app, &p).len()); x["author"] = works::face_of(app, &p.root); x }).collect() }
/// Every project that takes support now, for the home page. In no order that means anything: the
/// page turns them round by the day.
pub async fn all(State(app): S, h: axum::http::HeaderMap) -> Api<axum::response::Response> {
    let v: Vec<Project> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM projects WHERE open=1 AND stage='on' AND hidden IS NULL ORDER BY at DESC LIMIT 500"))?; let r = s.query_map([], row)?.collect(); r })?;
    Ok(works::tagged(&h, json!({"projects": v.iter().filter(|p| here(&app, p)).map(|p| { let mut x = brief(&app, p); x["count"] = json!(gathered(&app, p).len()); x["works"] = json!(p.works); x["author"] = works::face_of(&app, &p.root); x }).collect::<Vec<_>>()})))
}
/// The works of a project that are on the site.
pub fn works_of(app: &App, id: &str) -> Vec<Value> { load(app, id).filter(|p| here(app, p)).map(|p| gathered(app, &p)).unwrap_or_default() }
/// The projects a work belongs to.
pub fn of_work(app: &App, work: &str, root: &str) -> Vec<Value> {
    let v: Vec<Project> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM projects p WHERE root=? AND hidden IS NULL AND stage<>'draft' AND EXISTS(SELECT 1 FROM json_each(p.works) WHERE value=?) ORDER BY open DESC, at DESC LIMIT 5"))?; let r = s.query_map([root, work], row)?.collect(); r }).unwrap_or_default();
    v.iter().map(|p| brief(app, p)).collect()
}

pub async fn show(State(app): S, Maybe(me): Maybe, Path(id): Path<String>) -> Api<Json<Value>> {
    let p = load(&app, &id).filter(|p| p.hidden.as_deref() != Some("author")).ok_or_else(|| err::missing("project"))?;
    if let Some(rule) = &p.hidden { return Ok(Json(json!({"id": id, "hidden": rule}))) }
    let own = me.as_deref().is_some_and(|m| identity::root_of(&app, m).as_deref() == Some(&p.root));
    if p.stage == "draft" && !own { return Err(err::missing("project")) }
    if p.stage != "draft" && !here(&app, &p) { return Ok(Json(json!({"id": id, "hidden": "unverified"}))) }
    let member = p.company.as_deref().zip(me.as_deref()).is_some_and(|(c, m)| company::is_member(&app, c, m));
    let mut v = brief(&app, &p);
    v["works"] = json!(gathered(&app, &p));
    v["author"] = works::author_json(&app, &p.root);
    v["supporters"] = json!(crate::backers::of_project(&app, &id, own || member, me.as_deref()));
    v["mine"] = json!(own);
    v["member"] = json!(member);
    if p.company.is_some() { v["proposal"] = json!(company::agreed(&app, &id)); if own || member { v["act"] = json!(company::act_of(&app, &id)) } }
    if own || member { v["money"] = money(&app, &id)? }
    Ok(Json(v))
}

// ---------- the author's side

#[derive(Deserialize)]
pub struct Write { title: String, #[serde(default)] about: String, #[serde(default)] purpose: String, cover: Option<String>, works: Vec<String>, price: Option<String>, company: Option<String>, page: Option<Page>, #[serde(default)] lang: String }
/// The company's own page, for a company that has none yet.
#[derive(Deserialize)]
pub struct Page { name: String, #[serde(default)] about: String, price: Option<String> }
pub fn text(s: &str, most: usize) -> String { s.lines().map(|l| clean(l, most)).collect::<Vec<_>>().join("\n").trim().chars().take(most).collect() }
struct Clean { title: String, about: String, purpose: String, cover: Option<String>, works: Vec<String>, price: Option<String> }
fn check(app: &App, root: &str, q: &Write) -> Api<Clean> {
    let title = clean(&q.title, 40);
    if title.is_empty() { return Err(err::form("title")) }
    if q.works.len() > 100 { return Err(err::form("works")) }
    let mut w = vec![];
    for x in &q.works { if works::author_of(app, x).as_deref() != Some(root) { return Err(err::coded(403, "E_NOT_YOURS")) } if !w.contains(x) { w.push(x.clone()) } }
    if let Some(c) = &q.cover { if !crate::pictures::is(&app, c) { return Err(err::form("cover")) } }
    Ok(Clean { title, about: text(&q.about, 1000), purpose: text(&q.purpose, 300), cover: q.cover.clone(), works: w, price: monthly::priced(q.price.clone())? })
}
fn author(app: &App, a: &str) -> Api<String> { identity::root_of(app, a).filter(|r| bindings::joined(app, r)).ok_or_else(|| err::coded(403, "E_NOT_AUTHOR")) }
fn own(app: &App, a: &str, id: &str) -> Api<Project> { let p = load(app, id).filter(|p| p.hidden.as_deref() != Some("author")).ok_or_else(|| err::missing("project"))?; if author(app, a)? != p.root { return Err(err::forbidden("not the author")) } Ok(p) }
fn put(app: &App, id: &str, root: &str, c: &Clean, company: Option<&str>) -> Api<()> {
    let stage = if company.is_some() { "draft" } else { "on" };
    app.db.run(|d| d.execute("INSERT INTO projects(id,root,title,about,purpose,cover,works,price,open,at,company,stage) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12) ON CONFLICT(id) DO UPDATE SET title=?3,about=?4,purpose=?5,cover=?6,works=?7,price=?8,open=?9,company=?11,stage=?12", params![id, root, c.title, c.about, c.purpose, c.cover, json!(c.works).to_string(), c.price, company.is_none(), now(), company, stage]))?;
    Ok(())
}
/// Writes the proposal a draft waits for. A company that is none leaves no draft behind.
async fn ask(app: &Arc<App>, a: &str, id: &str, to: &str, page: Option<Page>, en: bool) -> Api<String> {
    let page = page.map(|p| company::page_of(&p.name, &p.about, p.price)).transpose()?;
    let p = load(app, id).ok_or_else(|| err::missing("project"))?;
    company::begin(app, a, to, &p, page, en).await
}
fn payee(q: &Write) -> Api<Option<String>> { q.company.as_deref().map(|c| parse_address(c.trim()).ok_or_else(|| err::form("company"))).transpose() }
pub async fn make(State(app): S, Me(a): Me, Json(q): Json<Write>) -> Api<Json<Value>> {
    limit(&app, &a, "project", 10)?;
    let root = author(&app, &a)?;
    let (c, to) = (check(&app, &root, &q)?, payee(&q)?);
    if app.db.run(|d| d.query_row("SELECT count(*) FROM projects WHERE root=? AND hidden IS NULL", [&root], |r| r.get::<_, i64>(0)))? >= 100 { return Err(err::form("too many")) }
    let id = hex_encode(&random::<8>()?);
    put(&app, &id, &root, &c, to.as_deref())?;
    if let Some(t) = &to { if let Err(e) = ask(&app, &a, &id, t, q.page, q.lang == "en").await { app.db.run(|d| d.execute("DELETE FROM projects WHERE id=? AND stage='draft'", [&id]))?; return Err(e) } }
    say(&app, &root);
    Ok(Json(json!({"id": id})))
}
pub async fn edit(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Write>) -> Api<Json<Value>> {
    limit(&app, &a, "project", 10)?;
    let p = own(&app, &a, &id)?;
    let (c, to) = (check(&app, &p.root, &q)?, payee(&q)?);
    match (p.stage.as_str(), &p.company) {
        // Nobody has agreed to it yet, so everything may change, whom the money goes to among it.
        ("draft", _) => {
            match &to {
                Some(t) => { let was = (p.company.clone(), Clean { title: p.title.clone(), about: p.about.clone(), purpose: p.purpose.clone(), cover: p.cover.clone(), works: p.works.clone(), price: p.price.clone() }); put(&app, &id, &p.root, &c, Some(t))?; if let Err(e) = ask(&app, &a, &id, t, q.page, q.lang == "en").await { put(&app, &id, &p.root, &was.1, was.0.as_deref())?; return Err(e) } if p.company.as_deref() != Some(t) { company::drop_acts(&app, &id, Some(t)) } }
                None => { put(&app, &id, &p.root, &c, None)?; company::drop_acts(&app, &id, None) }
            }
        }
        // The company agreed to these words; the works in it are the author's to choose.
        (_, Some(t)) => {
            if to.as_ref() != Some(t) || c.title != p.title || c.about != p.about || c.purpose != p.purpose || c.price != p.price { return Err(err::coded(409, "E_BY_COMPANY")) }
            app.db.run(|d| d.execute("UPDATE projects SET cover=?,works=? WHERE id=?", params![c.cover, json!(c.works).to_string(), id]))?;
        }
        _ => {
            if to.is_some() { return Err(err::coded(409, "E_NEW_PROJECT")) }
            app.db.run(|d| d.execute("UPDATE projects SET title=?,about=?,purpose=?,cover=?,works=?,price=? WHERE id=?", params![c.title, c.about, c.purpose, c.cover, json!(c.works).to_string(), c.price, id]))?;
        }
    }
    tell(&app, &p);
    Ok(Json(json!({"id": id})))
}
#[derive(Deserialize)]
pub struct Turn { open: bool }
/// A project a company agreed to is ended by its author for good; one of the author's own can be
/// opened again.
pub async fn turn(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Turn>) -> Api<Json<Value>> {
    let p = own(&app, &a, &id)?;
    if p.company.is_some() { if q.open || p.stage != "on" { return Err(err::coded(409, "E_BY_COMPANY")) } app.db.run(|d| d.execute("UPDATE projects SET open=0, stage='done' WHERE id=?", [&id]))?; }
    else { app.db.run(|d| d.execute("UPDATE projects SET open=? WHERE id=?", params![q.open, id]))?; }
    if !q.open { monthly::closed_for(&app, "project=?", &id, "closed") }
    tell(&app, &p);
    Ok(Json(json!({"open": q.open})))
}
pub async fn withdraw(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let p = own(&app, &a, &id)?;
    if p.company.is_some() && p.stage != "draft" { return Err(err::coded(409, "E_BY_COMPANY")) }
    app.db.run(|d| d.execute("UPDATE projects SET hidden='author', cover=NULL WHERE id=? AND hidden IS NULL", [&id]))?;
    company::drop_acts(&app, &id, None);
    monthly::closed_for(&app, "project=?", &id, "closed");
    tell(&app, &p);
    Ok(Json(json!({})))
}
/// What a company is asked to agree to, as it will stand on the page.
#[allow(clippy::too_many_arguments)]
pub fn content(app: &App, p: &Project, act: &str, title: &str, about: &str, purpose: &str, price: Option<String>) -> Api<Value> {
    let title = clean(title, 40);
    if title.is_empty() { return Err(err::form("title")) }
    let mut v = json!({"act": act, "project": p.id, "title": title, "about": text(about, 1000), "purpose": text(purpose, 300), "by": p.root, "byName": works::face_of(app, &p.root)["name"].as_str().unwrap_or("")});
    if let Some(x) = monthly::priced(price)? { v["price"] = json!(x) }
    if act != "project.open" { v["prev"] = json!(p.version) }
    Ok(v)
}
/// The company has agreed: what it agreed to is what stands from now on.
pub fn settle(app: &App, id: &str, version: &str, stage: &str, v: &Value) -> rusqlite::Result<()> {
    app.db.run(|d| if stage == "ended" { d.execute("UPDATE projects SET stage='ended', open=0, version=? WHERE id=?", params![version, id]) } else {
        d.execute("UPDATE projects SET title=?, about=?, purpose=?, price=?, version=?, at=CASE WHEN stage='draft' THEN ? ELSE at END, stage='on', open=1 WHERE id=?", params![v["title"].as_str().unwrap_or(""), v["about"].as_str().unwrap_or(""), v["purpose"].as_str().unwrap_or(""), v["price"].as_str(), version, now(), id])
    })?;
    if let Some(p) = load(app, id) { tell(app, &p) }
    Ok(())
}
pub async fn cover(State(app): S, Me(a): Me, body: Bytes) -> Api<Json<Value>> {
    limit(&app, &a, "image", 20)?;
    author(&app, &a)?;
    Ok(Json(json!({"sha": crate::pictures::take(&app, &a, body, 1600).await?.0})))
}

// ---------- which payments were for which project

/// The reader's page says, before the payment, what it will be for. A payment by a known wallet
/// is told by its wallet, amount and address; one by code by its amount and address, once the
/// reader has said it is theirs, or some minutes after the page went quiet.
#[derive(Deserialize)]
pub struct Meant { chain: u64, value: String, payer: Option<String> }
pub async fn meant(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Path(id): Path<String>, Json(q): Json<Meant>) -> Api<Json<Value>> {
    let p = load(&app, &id).filter(|p| here(&app, p)).ok_or_else(|| err::missing("project"))?;
    announced(&app, &ip, &p.root, Some(&id), q).await
}
/// The same for an author: a payment whose payer gives no name leaves nothing else here, and the
/// author would not know that it came by this site.
pub async fn meant_for(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Path(root): Path<String>, Json(q): Json<Meant>) -> Api<Json<Value>> { announced(&app, &ip, &root.to_lowercase(), None, q).await }
async fn announced(app: &Arc<App>, ip: &str, root: &str, project: Option<&str>, q: Meant) -> Api<Json<Value>> {
    limit(app, ip, "meant", 20)?;
    let to = match payable(app, root, None, project).await? { Ok(x) => x.to, Err(v) => return Ok(Json(v)) };
    let payer = q.payer.as_deref().map(|x| parse_address(x).ok_or_else(|| err::form("payer"))).transpose()?;
    let value: u128 = q.value.parse().ok().filter(|v| *v > 0).ok_or_else(|| err::form("value"))?;
    let c = app.chain(q.chain).ok_or_else(|| err::form("chain"))?;
    let next = c.rpc.block_number().await.map_err(|e| err::unread(e.to_string()))?;
    let key = hex_encode(&random::<16>()?);
    let (t, by_code) = (now(), payer.is_none());
    app.db.run(|d| d.execute("INSERT INTO meant(id,project,root,chain,to_address,value,payer,nots,next,after,until) VALUES(?,?,?,?,?,?,?,'[]',?,?,?)", params![key, project.unwrap_or(""), root, q.chain as i64, to, value.to_string(), payer, next as i64, if by_code { t + 600 } else { t }, t + if by_code { 3600 } else { 6 * 3600 }]))?;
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

struct Open { id: String, project: String, root: String, chain: u64, to: String, value: String, payer: Option<String>, nots: Vec<String>, next: u64, until: i64 }
/// Looks on the chain for the payments that were announced.
pub async fn books(app: Arc<App>) {
    let pad = |a: &str| format!("0x{:0>64}", a.trim_start_matches("0x"));
    // Named payments to authors were not in the book before.
    let _ = app.db.run(|c| c.execute("INSERT OR IGNORE INTO paid(chain,tx,log_index,project,root,payer,value,time) SELECT chain,tx,log_index,'',root,payer,value,time FROM supports WHERE state='settled' AND project IS NULL", []));
    loop {
        unnamed(&app);
        tokio::time::sleep(std::time::Duration::from_secs(if app.cfg.sample { 2 } else { 20 })).await;
        let v: Vec<Open> = app.db.run(|c| { let mut s = c.prepare("SELECT id,project,chain,to_address,value,payer,nots,next,until,root FROM meant WHERE after<=? ORDER BY until LIMIT 200")?; let r = s.query_map([now()], |r| Ok(Open { id: r.get(0)?, project: r.get(1)?, chain: r.get::<_, i64>(2)? as u64, to: r.get(3)?, value: r.get(4)?, payer: r.get(5)?, nots: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(), next: r.get::<_, i64>(7)? as u64, until: r.get(8)?, root: r.get(9)? }))?.collect(); r }).unwrap_or_default();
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
                if enter(&app, &m.project, &m.root, m.chain, &tx, n as i64, &from, &m.value, at) { done = true; break }
            }
            let _ = app.db.run(|d| if done || now() > m.until { d.execute("DELETE FROM meant WHERE id=?", [&m.id]) } else { d.execute("UPDATE meant SET next=? WHERE id=?", params![upto as i64 + 1, m.id]) });
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn enter(app: &App, project: &str, root: &str, chain: u64, tx: &str, log: i64, from: &str, value: &str, at: i64) -> bool {
    // What the payer has signed for stands before what a page said.
    let n = app.db.run(|c| c.execute("INSERT OR IGNORE INTO paid(chain,tx,log_index,project,root,payer,value,time,told) SELECT ?1,?2,?3,?4,?5,?6,?7,?8,0 WHERE NOT EXISTS(SELECT 1 FROM supports WHERE chain=?1 AND tx=?2 AND log_index=?3 AND coalesce(project,'')<>?4)", params![chain as i64, tx, log, project, root, from, value, at])).unwrap_or(0);
    if n > 0 { match load(app, project) { Some(p) => tell(app, &p), None => app.bus.say(format!("author:{root}"), "author", json!({"root": root})) } }
    n > 0
}
/// A signed payment has settled: its signer says what it was for.
#[allow(clippy::too_many_arguments)]
pub fn signed(app: &App, root: &str, project: Option<&str>, chain: i64, tx: &str, log: i64, from: &str, value: &str, at: i64) {
    let _ = app.db.run(|c| c.execute("INSERT INTO paid(chain,tx,log_index,project,root,payer,value,time,told) VALUES(?,?,?,?,?,?,?,?,1) ON CONFLICT(chain,tx,log_index) DO UPDATE SET project=excluded.project, root=excluded.root, told=1", params![chain, tx, log, project.unwrap_or(""), root, from, value, at]));
}
/// Payments nobody has put a name to some minutes after they came: the author hears of them once.
fn unnamed(app: &App) {
    let wait = if app.cfg.sample { 15 } else { 600 };
    let v: Vec<(i64, String, i64, String, String, String, bool)> = app.db.run(|c| { let mut s = c.prepare("SELECT p.chain,p.tx,p.log_index,p.project,p.root,p.value,EXISTS(SELECT 1 FROM supports s WHERE s.chain=p.chain AND s.tx=p.tx AND s.log_index=p.log_index) FROM paid p WHERE p.told=0 AND p.time<? LIMIT 50")?; let r = s.query_map([now() - wait], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect(); r }).unwrap_or_default();
    for (chain, tx, log, project, root, value, named) in v {
        if app.db.run(|c| c.execute("UPDATE paid SET told=1 WHERE chain=? AND tx=? AND log_index=?", params![chain, tx, log])).is_err() || named { continue }
        let p = load(app, &project);
        for h in company::hears(app, p.as_ref().map(|p| p.root.as_str()).unwrap_or(&root), p.as_ref().map(|p| p.id.as_str())) { crate::accounts::notice(app, &h, "unsigned", json!({"value": value, "project": p.as_ref().map(|p| &p.id), "root": root})) }
    }
}
/// For the author only: every payment to the project, and their sum.
fn money(app: &App, id: &str) -> Api<Value> { book(app, "p.project=?", id) }
/// The same for what was given to the author and to no project.
pub fn money_of(app: &App, root: &str) -> Api<Value> { book(app, "p.project='' AND p.root=?", root) }
fn book(app: &App, wh: &str, id: &str) -> Api<Value> {
    let v: Vec<Value> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT p.chain,p.tx,p.payer,p.value,p.time,coalesce((SELECT name FROM supports s WHERE s.chain=p.chain AND s.tx=p.tx AND s.log_index=p.log_index AND s.state<>'hidden'),(SELECT s.name FROM charges c JOIN supports s ON s.plan=c.sub AND s.state<>'hidden' WHERE c.tx=p.tx)),EXISTS(SELECT 1 FROM charges c WHERE c.tx=p.tx) FROM paid p WHERE {wh} ORDER BY p.time DESC"))?; let r = s.query_map([id], |r| Ok(json!({"chain": r.get::<_, i64>(0)?, "tx": r.get::<_, String>(1)?, "payer": r.get::<_, String>(2)?, "value": r.get::<_, String>(3)?, "at": r.get::<_, i64>(4)?, "name": r.get::<_, Option<String>>(5)?, "monthly": r.get::<_, bool>(6)?})))?.collect(); r })?;
    let sum: u128 = v.iter().filter_map(|x| x["value"].as_str()?.parse::<u128>().ok()).sum();
    Ok(json!({"sum": sum.to_string(), "count": v.len(), "list": v.into_iter().take(200).collect::<Vec<_>>()}))
}
