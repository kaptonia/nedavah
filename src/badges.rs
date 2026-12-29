//! A badge is an author's own sign, drawn by the author and given by hand to people who have
//! supported them. Whoever is given one decides whether to take it and whether to wear it; one is
//! worn at a time, beside the name, wherever the name is shown.
use crate::accounts::{address, blocked, card, notice};
use crate::db::now;
use crate::error::{self as err, Api};
use crate::resolve::clean;
use crate::web::{limit, Me, S};
use crate::{bindings, identity, projects, App};
use akhuzan_market::crypto::{hex_encode, random, sha256};
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

const LOOK: &str = "b.id,b.root,b.name,b.words,b.pic,b.glyph,b.tone";
fn look(r: &rusqlite::Row) -> rusqlite::Result<Value> { Ok(json!({"id": r.get::<_, String>(0)?, "root": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "words": r.get::<_, String>(3)?, "pic": r.get::<_, Option<String>>(4)?, "glyph": r.get::<_, String>(5)?, "tone": r.get::<_, i64>(6)?})) }
/// Adds whose badge it is. While its author is not verified a badge is not shown.
fn whose(app: &App, mut v: Value) -> Option<Value> {
    let root = v["root"].as_str()?.to_string();
    let a = identity::kept(app, &root)?.0;
    if a.moved.is_some() || !bindings::joined(app, &root) { return None }
    v["author"] = json!(a.name.or_else(|| bindings::of_root(app, &root).into_iter().find(|b| b.state == "ok").and_then(|b| b.display)));
    Some(v)
}
/// The badge an account wears.
pub fn worn(app: &App, a: &str) -> Option<Value> {
    let v = app.db.run(|c| c.query_row(&format!("SELECT {LOOK} FROM accounts a JOIN given g ON g.badge=a.wears AND g.account=a.address AND g.state='kept' JOIN badges b ON b.id=g.badge AND b.hidden IS NULL WHERE a.address=? AND a.suspended=0"), [a], look).optional()).ok().flatten()?;
    whose(app, v)
}
fn held(app: &App, a: &str, state: &str) -> Vec<Value> {
    let v: Vec<Value> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {LOOK} FROM given g JOIN badges b ON b.id=g.badge AND b.hidden IS NULL WHERE g.account=? AND g.state=? ORDER BY g.at DESC LIMIT 200"))?; let r = s.query_map([a, state], look)?.collect(); r }).unwrap_or_default();
    v.into_iter().filter_map(|x| whose(app, x)).collect()
}
pub fn kept(app: &App, a: &str) -> Vec<Value> { held(app, a, "kept") }
/// The kinds an author has made.
pub fn of_root(app: &App, root: &str) -> Vec<Value> { app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {LOOK} FROM badges b WHERE root=? AND hidden IS NULL ORDER BY at"))?; let r = s.query_map([root], look)?.collect(); r }).unwrap_or_default() }
pub fn named(app: &App, id: &str) -> Option<(String, String)> { app.db.run(|c| c.query_row("SELECT name,root FROM badges WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()).ok().flatten() }

// ---------- the author's side

fn author(app: &App, a: &str) -> Api<String> { identity::root_of(app, a).filter(|r| bindings::joined(app, r)).ok_or_else(|| err::coded(403, "E_NOT_AUTHOR")) }
fn own(app: &App, a: &str, id: &str) -> Api<(String, String)> { let (n, r) = named(app, id).ok_or_else(|| err::missing("badge"))?; if author(app, a)? != r { return Err(err::forbidden("not the author")) } Ok((n, r)) }
fn say(app: &App, root: &str) { app.bus.say(format!("author:{root}"), "author", json!({"root": root})) }

pub async fn list(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    let root = author(&app, &a)?;
    let v: Vec<Value> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {LOOK}, b.hidden, (SELECT count(*) FROM given WHERE badge=b.id AND state='kept'), (SELECT count(*) FROM given WHERE badge=b.id AND state='offered') FROM badges b WHERE root=? ORDER BY at"))?; let r = s.query_map([&root], |r| { let mut v = look(r)?; v["hidden"] = json!(r.get::<_, Option<String>>(7)?); v["kept"] = json!(r.get::<_, i64>(8)?); v["waiting"] = json!(r.get::<_, i64>(9)?); Ok(v) })?.collect(); r })?;
    Ok(Json(json!({"badges": v})))
}
#[derive(Deserialize)]
pub struct Write { name: String, #[serde(default)] words: String, #[serde(default)] glyph: String, tone: i64, pic: Option<String> }
fn check(app: &App, q: Write) -> Api<Write> {
    let (name, words, glyph) = (clean(&q.name, 12), clean(&q.words, 60), clean(&q.glyph, 2));
    if name.is_empty() { return Err(err::form("name")) }
    if !(0..8).contains(&q.tone) { return Err(err::form("tone")) }
    if let Some(p) = &q.pic { if app.db.run(|d| d.query_row("SELECT 1 FROM images WHERE sha=?", [p], |_| Ok(())).optional())?.is_none() { return Err(err::form("picture")) } } else if glyph.is_empty() { return Err(err::form("face")) }
    Ok(Write { name, words, glyph, ..q })
}
pub async fn make(State(app): S, Me(a): Me, Json(q): Json<Write>) -> Api<Json<Value>> {
    limit(&app, &a, "badge", 10)?;
    let (root, q) = (author(&app, &a)?, check(&app, q)?);
    if app.db.run(|d| d.query_row("SELECT count(*) FROM badges WHERE root=?", [&root], |r| r.get::<_, i64>(0)))? >= 20 { return Err(err::coded(409, "E_BADGES")) }
    let id = hex_encode(&random::<8>()?);
    app.db.run(|d| d.execute("INSERT INTO badges(id,root,name,words,pic,glyph,tone,at) VALUES(?,?,?,?,?,?,?,?)", params![id, root, q.name, q.words, q.pic, q.glyph, q.tone, now()]))?;
    say(&app, &root);
    Ok(Json(json!({"id": id})))
}
pub async fn edit(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Write>) -> Api<Json<Value>> {
    limit(&app, &a, "badge", 10)?;
    let (_, root) = own(&app, &a, &id)?;
    let q = check(&app, q)?;
    app.db.run(|d| d.execute("UPDATE badges SET name=?,words=?,pic=?,glyph=?,tone=? WHERE id=?", params![q.name, q.words, q.pic, q.glyph, q.tone, id]))?;
    say(&app, &root);
    Ok(Json(json!({"id": id})))
}
pub async fn drop(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let (_, root) = own(&app, &a, &id)?;
    app.db.tx(|c| -> rusqlite::Result<()> { c.execute("UPDATE accounts SET wears=NULL WHERE wears=?", [&id])?; c.execute("DELETE FROM given WHERE badge=?", [&id])?; c.execute("DELETE FROM badges WHERE id=?", [&id])?; Ok(()) })?;
    say(&app, &root);
    Ok(Json(json!({})))
}
/// The picture is squared, shrunk and written anew; what is see-through stays so.
pub async fn picture(State(app): S, Me(a): Me, body: Bytes) -> Api<Json<Value>> {
    limit(&app, &a, "image", 20)?;
    author(&app, &a)?;
    let img = crate::accounts::decoded(&body)?.resize_to_fill(160, 160, image::imageops::FilterType::Lanczos3).to_rgba8();
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).map_err(|_| err::form("image"))?;
    let out = out.into_inner();
    let sha = hex_encode(&sha256(&out));
    app.db.run(|c| c.execute("INSERT OR IGNORE INTO images VALUES(?,?,160,160,?,?)", params![sha, out, a, now()]))?;
    Ok(Json(json!({"sha": sha})))
}

struct Backer { last: i64, plain: bool, monthly: bool, projects: BTreeSet<String>, seen: bool, name: String }
/// Everybody who has told this author who they are, by their account here.
fn backers(app: &App, root: &str) -> (HashMap<String, Backer>, usize) {
    let mine = identity::kept(app, root).map(|x| x.0.here).unwrap_or_default();
    let (mut m, mut none) = (HashMap::<String, Backer>::new(), BTreeSet::new());
    for x in crate::backers::lines(app, "root=?1", root) {
        let Some(who) = x.who else { none.insert(x.payer); continue };
        if mine.contains(&who) { continue }
        let b = m.entry(who).or_insert(Backer { last: 0, plain: false, monthly: false, projects: BTreeSet::new(), seen: false, name: String::new() });
        b.last = x.time; b.name = x.name; b.seen |= !x.quiet; b.monthly |= x.active && x.project.is_none();
        match x.project { Some(p) => { b.projects.insert(p); } None => b.plain |= x.plan.is_none() }
    }
    (m, none.len())
}
pub async fn people(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let (_, root) = own(&app, &a, &id)?;
    let has: HashMap<String, String> = app.db.run(|c| { let mut s = c.prepare("SELECT account,state FROM given WHERE badge=?")?; let r = s.query_map([&id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect(); r })?;
    let (mut m, none) = backers(&app, &root);
    // Somebody who has it stays in the list even after taking their name off.
    for w in has.keys() { m.entry(w.clone()).or_insert(Backer { last: 0, plain: false, monthly: false, projects: BTreeSet::new(), seen: true, name: String::new() }); }
    let mut v: Vec<(i64, Value)> = m.into_iter().map(|(w, b)| (b.last, json!({"by": card(&app, &w), "said": b.name, "last": b.last, "plain": b.plain, "monthly": b.monthly, "projects": b.projects.iter().filter_map(|p| projects::title(&app, p)).collect::<Vec<_>>(), "open": b.seen, "state": has.get(&w)}))).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    Ok(Json(json!({"people": v.into_iter().map(|x| x.1).collect::<Vec<_>>(), "without": none})))
}
#[derive(Deserialize)]
pub struct Give { accounts: Vec<String> }
pub async fn give(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Give>) -> Api<Json<Value>> {
    limit(&app, &a, "give", 20)?;
    let (name, root) = own(&app, &a, &id)?;
    if q.accounts.is_empty() || q.accounts.len() > 500 { return Err(err::form("accounts")) }
    let (m, _) = backers(&app, &root);
    let mut n = 0;
    for w in q.accounts {
        let w = address(&w)?;
        if !m.contains_key(&w) { return Err(err::coded(403, "E_NOT_BACKER")) }
        if blocked(&app, &w, &a) { continue }
        // Whoever has said no is not asked again.
        if app.db.run(|c| c.execute("INSERT OR IGNORE INTO given(badge,account,state,at) VALUES(?,?,'offered',?)", params![id, w, now()]))? > 0 { n += 1; notice(&app, &w, "badge", json!({"from": a, "badge": id, "name": name})) }
    }
    Ok(Json(json!({"given": n})))
}
pub async fn back(State(app): S, Me(a): Me, Path((id, who)): Path<(String, String)>) -> Api<Json<Value>> {
    let (name, _) = own(&app, &a, &id)?;
    let who = address(&who)?;
    let was: Option<String> = app.db.tx(|c| -> rusqlite::Result<Option<String>> { c.execute("UPDATE accounts SET wears=NULL WHERE address=? AND wears=?", [&who, &id])?; c.query_row("DELETE FROM given WHERE badge=? AND account=? AND state<>'declined' RETURNING state", [&id, &who], |r| r.get(0)).optional() })?;
    if was.as_deref() == Some("kept") { notice(&app, &who, "badge-back", json!({"from": a, "name": name})) }
    Ok(Json(json!({})))
}

// ---------- the side of whoever is given one

fn mine(app: &App, a: &str) -> Value { json!({"offered": held(app, a, "offered"), "kept": kept(app, a), "wears": worn(app, a).map(|w| w["id"].clone())}) }
pub async fn given(State(app): S, Me(a): Me) -> Api<Json<Value>> { Ok(Json(mine(&app, &a))) }
#[derive(Deserialize)]
pub struct Answer { keep: bool }
/// Takes a badge, or sends it back. The first one taken is worn at once.
pub async fn answer(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Answer>) -> Api<Json<Value>> {
    let n = app.db.tx(|c| -> rusqlite::Result<usize> {
        let n = c.execute("UPDATE given SET state=? WHERE badge=? AND account=? AND state IN ('offered','kept')", [if q.keep { "kept" } else { "declined" }, &id, &a])?;
        if n > 0 { if q.keep { c.execute("UPDATE accounts SET wears=?1 WHERE address=?2 AND (wears IS NULL OR NOT EXISTS(SELECT 1 FROM given WHERE badge=accounts.wears AND account=?2 AND state='kept'))", [&id, &a])?; } else { c.execute("UPDATE accounts SET wears=NULL WHERE address=? AND wears=?", [&a, &id])?; } }
        Ok(n)
    })?;
    if n == 0 { return Err(err::missing("badge")) }
    Ok(Json(mine(&app, &a)))
}
#[derive(Deserialize)]
pub struct Wear { badge: Option<String> }
pub async fn wear(State(app): S, Me(a): Me, Json(q): Json<Wear>) -> Api<Json<Value>> {
    if let Some(b) = &q.badge { if app.db.run(|c| c.query_row("SELECT 1 FROM given WHERE badge=? AND account=? AND state='kept'", [b, &a], |_| Ok(())).optional())?.is_none() { return Err(err::missing("badge")) } }
    app.db.run(|c| c.execute("UPDATE accounts SET wears=? WHERE address=?", params![q.badge, a]))?;
    Ok(Json(mine(&app, &a)))
}
