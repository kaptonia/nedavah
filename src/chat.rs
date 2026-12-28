//! Private messages and groups.
//!
//! In a `dm`, a `shop` talk and a `group` everything said is sealed in the sender's browser. The
//! server keeps, for each epoch of a talk, the talk's key wrapped once for every member, and
//! bodies it cannot open. A new epoch begins whenever somebody leaves. A `room` is public and
//! says so: its messages are plain.
//!
//! What the server does know: who is in a talk, who sent something and when, and how long it is.
use crate::accounts::{self, blocked, card, cards, find, notice, signed_by};
use crate::db::now;
use crate::error::{self as err, Api};
use crate::identity;
use crate::resolve::clean;
use crate::web::{limit, Maybe, Me, S};
use crate::App;
use akhuzan_market::{crypto, eth};
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const GROUP_MAX: usize = 200;

pub fn follows(app: &App, who: &str, whom: &str) -> bool {
    let mut t = vec![whom.to_string()];
    t.extend(identity::root_of(app, whom));
    app.db.run(|c| { for x in &t { if c.query_row("SELECT 1 FROM follows WHERE account=? AND target=?", [who, x], |_| Ok(())).optional()?.is_some() { return Ok(true) } } Ok(false) }).unwrap_or(false)
}

// ---------- message keys

pub fn key_text(address: &str, key: &str, made: i64) -> String { format!("Nedavah message key\naddress:{address}\nkey:{key}\nmade:{made}") }
fn key_address(hex: &str) -> Option<String> {
    let b = crypto::hex_decode(hex.trim_start_matches("0x")).filter(|b| b.len() == 33)?;
    k256::ecdsa::VerifyingKey::from_sec1_bytes(&b).ok().map(|k| eth::key_address(&k))
}
/// What a sender signs inside the seal, so that a reported message can be shown to be theirs.
pub fn said_text(talk: &str, id: &str, sender: &str, body: &str) -> String { format!("nedavah.message/1\ntalk:{talk}\nid:{id}\nfrom:{sender}\nbody:{}", crypto::hex_encode(&crypto::sha256(body.as_bytes()))) }
pub fn said_by(app: &App, sender: &str, text: &str, sig: &str) -> bool {
    app.db.run(|c| c.query_row("SELECT pub FROM message_keys WHERE address=?", [sender], |r| r.get::<_, String>(0)).optional()).ok().flatten().and_then(|p| key_address(&p)).is_some_and(|a| signed_by(text, sig, &a))
}

#[derive(Deserialize)]
pub struct NewKey { key: String, made: i64, signature: String, mode: String }
/// The account signs its message key, so no one, this server included, can pass off another. It
/// is set once: a changed key would leave every earlier message unreadable.
pub async fn set_key(State(app): S, Me(a): Me, Json(q): Json<NewKey>) -> Api<Json<Value>> {
    let k = q.key.to_lowercase();
    if key_address(&k).is_none() || !["words", "wallet", "phrase"].contains(&q.mode.as_str()) || (q.made - now()).abs() > 900 { return Err(err::form("key")) }
    let text = key_text(&a, &k, q.made);
    if !signed_by(&text, &q.signature, &a) { return Err(err::coded(403, "E_SIGNATURE")) }
    let had: Option<String> = app.db.run(|c| c.query_row("SELECT pub FROM message_keys WHERE address=?", [&a], |r| r.get(0)).optional())?;
    match had { Some(h) if h == k => return Ok(Json(json!({}))), Some(_) => return Err(err::taken("key")), None => {} }
    app.db.run(|c| c.execute("INSERT INTO message_keys VALUES(?,?,?,?,?,?)", params![a, k, q.made, text, q.signature, q.mode]))?;
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Of { of: String }
pub async fn keys(State(app): S, Me(_): Me, Query(q): Query<Of>) -> Api<Json<Value>> {
    let v: Vec<Value> = q.of.split(',').take(GROUP_MAX).filter_map(|a| app.db.run(|c| c.query_row("SELECT address,pub,message,signature FROM message_keys WHERE address=?", [a.to_lowercase()], |r| Ok(json!({"address": r.get::<_, String>(0)?, "key": r.get::<_, String>(1)?, "message": r.get::<_, String>(2)?, "signature": r.get::<_, String>(3)?}))).optional()).ok().flatten()).collect();
    Ok(Json(json!({"keys": v})))
}

// ---------- talks

#[derive(Debug, Clone)]
struct Talk { id: String, kind: String, root: Option<String>, meta: String, meta_epoch: i64, epoch: i64, stale: bool, seq: i64, last_at: i64, post: String, gone: bool }
#[derive(Debug, Clone)]
struct Seat { role: String, state: String, from: i64, read: i64, pinned: bool, muted: bool, silent: i64, cleared: i64, hidden: bool }
fn talk(app: &App, id: &str) -> Api<Talk> {
    app.db.run(|c| c.query_row("SELECT id,kind,root,meta,meta_epoch,epoch,stale,seq,last_at,post_rule,gone FROM talks WHERE id=?", [id], |r| Ok(Talk { id: r.get(0)?, kind: r.get(1)?, root: r.get(2)?, meta: r.get(3)?, meta_epoch: r.get(4)?, epoch: r.get(5)?, stale: r.get(6)?, seq: r.get(7)?, last_at: r.get(8)?, post: r.get(9)?, gone: r.get(10)? })).optional())?.filter(|t| !t.gone).ok_or_else(|| err::missing("talk"))
}
fn seat(app: &App, id: &str, a: &str) -> Option<Seat> {
    app.db.run(|c| c.query_row("SELECT role,state,from_seq,read_seq,pinned,muted,silent_until,cleared_seq,hidden FROM members WHERE talk=? AND account=?", [id, a], |r| Ok(Seat { role: r.get(0)?, state: r.get(1)?, from: r.get(2)?, read: r.get(3)?, pinned: r.get(4)?, muted: r.get(5)?, silent: r.get(6)?, cleared: r.get(7)?, hidden: r.get(8)? })).optional()).ok().flatten()
}
fn mine_in(app: &App, id: &str, a: &str) -> Api<(Talk, Seat)> {
    let t = talk(app, id)?;
    let s = seat(app, id, a).filter(|s| ["active", "request", "pending"].contains(&s.state.as_str())).ok_or_else(|| err::missing("talk"))?;
    Ok((t, s))
}
fn boss(s: &Seat) -> bool { s.state == "active" && (s.role == "owner" || s.role == "admin") }
fn who_in(app: &App, id: &str) -> Vec<(String, String, String, i64, i64)> {
    app.db.run(|c| { let mut s = c.prepare("SELECT account,role,state,read_seq,silent_until FROM members WHERE talk=? AND state IN ('active','request','pending') ORDER BY role='owner' DESC, role='admin' DESC, at")?; let r = s.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect(); r }).unwrap_or_default()
}
fn tell(app: &App, t: &Talk, kind: &'static str, data: Value) {
    if t.kind == "room" { app.bus.say(format!("talk:{}", t.id), kind, data.clone()); }
    for (a, _, st, ..) in who_in(app, &t.id) { if kind != "message" || (t.kind != "room" && st != "pending") { app.bus.me(&a, kind, data.clone()) } }
}

fn message(r: &rusqlite::Row) -> rusqlite::Result<Value> { Ok(json!({"seq": r.get::<_, i64>(0)?, "id": r.get::<_, String>(1)?, "from": r.get::<_, String>(2)?, "epoch": r.get::<_, i64>(3)?, "body": r.get::<_, String>(4)?, "at": r.get::<_, i64>(5)?, "gone": r.get::<_, bool>(6)?, "quiet": r.get::<_, bool>(7)?})) }
const MSG: &str = "seq,id,sender,epoch,body,at,gone,quiet";

/// A talk as one member sees it.
fn view(app: &App, t: &Talk, me: Option<&str>) -> Value {
    let s = me.and_then(|m| seat(app, &t.id, m));
    let people = who_in(app, &t.id);
    let who: Vec<String> = people.iter().map(|p| p.0.clone()).collect();
    let floor = s.as_ref().map(|s| s.from.max(s.cleared)).unwrap_or(0);
    let last: Option<Value> = if s.as_ref().is_some_and(|s| s.state == "pending") { None } else { app.db.run(|c| c.query_row(&format!("SELECT {MSG} FROM messages WHERE talk=? AND seq>? AND quiet=0 ORDER BY seq DESC LIMIT 1"), params![t.id, floor], message).optional()).ok().flatten() };
    let unread: i64 = match (&s, me) { (Some(s), Some(m)) if s.state != "pending" => app.db.run(|c| c.query_row("SELECT count(*) FROM messages WHERE talk=? AND seq>? AND sender<>? AND quiet=0 AND gone=0", params![t.id, s.read.max(floor), m], |r| r.get(0))).unwrap_or(0), _ => 0 };
    let boxes: HashMap<String, Value> = me.map(|m| app.db.run(|c| { let mut q = c.prepare("SELECT epoch,box,by_account FROM talk_keys WHERE talk=? AND account=?")?; let r = q.query_map([&t.id, m], |r| Ok((r.get::<_, i64>(0)?.to_string(), json!({"box": r.get::<_, String>(1)?, "by": r.get::<_, String>(2)?}))))?.collect(); r }).unwrap_or_default()).unwrap_or_default();
    let c = cards(app, &who);
    let shop = t.root.as_ref().map(|r| json!({"root": r, "name": identity::kept(app, r).and_then(|x| x.0.name)}));
    let show_read = t.kind == "dm" || t.kind == "shop";
    json!({"id": t.id, "kind": t.kind, "root": t.root, "shop": shop, "meta": t.meta, "metaEpoch": t.meta_epoch, "epoch": t.epoch, "stale": t.stale, "seq": t.seq, "lastAt": t.last_at, "post": t.post, "last": last, "unread": unread, "keys": boxes,
        "members": people.iter().map(|(a, role, st, read, sil)| json!({"account": a, "role": role, "state": st, "read": if show_read && receipts(app, a) && me.is_some_and(|m| receipts(app, m)) { json!(read) } else { Value::Null }, "silent": if *sil > now() { *sil } else { 0 }, "by": c.get(a)})).collect::<Vec<_>>(),
        "me": s.map(|s| json!({"role": s.role, "state": s.state, "read": s.read, "from": floor, "pinned": s.pinned, "muted": s.muted, "hidden": s.hidden, "silent": if s.silent > now() { s.silent } else { 0 }}))})
}
fn receipts(app: &App, a: &str) -> bool { app.db.run(|c| c.query_row("SELECT receipts FROM accounts WHERE address=?", [a], |r| r.get(0))).unwrap_or(false) }

pub async fn list(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    let ids: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT m.talk FROM members m JOIN talks t ON t.id=m.talk WHERE m.account=? AND m.state IN ('active','request','pending') AND t.gone=0 ORDER BY t.last_at DESC LIMIT 500")?; let r = s.query_map([&a], |r| r.get(0))?.collect(); r })?;
    Ok(Json(json!({"talks": ids.iter().filter_map(|i| talk(&app, i).ok()).map(|t| view(&app, &t, Some(&a))).collect::<Vec<_>>()})))
}
pub async fn one(State(app): S, Maybe(me): Maybe, Path(id): Path<String>) -> Api<Json<Value>> {
    let t = talk(&app, &id)?;
    if t.kind != "room" { let m = me.as_deref().ok_or_else(err::auth)?; mine_in(&app, &id, m)?; }
    Ok(Json(view(&app, &t, me.as_deref())))
}
pub async fn public(State(app): S) -> Api<Json<Value>> {
    let v: Vec<(String, String, Option<String>, i64)> = app.db.run(|c| { let mut s = c.prepare("SELECT id,meta,root,last_at FROM talks WHERE kind='room' AND gone=0 ORDER BY last_at DESC LIMIT 200")?; let r = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect(); r })?;
    Ok(Json(json!({"rooms": v.into_iter().map(|(i, m, r, at)| room(&app, i, m, r, at)).collect::<Vec<_>>()})))
}
fn room(app: &App, id: String, meta: String, root: Option<String>, at: i64) -> Value {
    let n: i64 = app.db.run(|c| c.query_row("SELECT count(*) FROM members WHERE talk=? AND state='active'", [&id], |r| r.get(0))).unwrap_or(0);
    json!({"id": id, "meta": serde_json::from_str::<Value>(&meta).unwrap_or_default(), "root": root, "name": root.as_ref().and_then(|r| identity::kept(app, r)).and_then(|x| x.0.name), "people": n, "lastAt": at})
}
pub fn rooms_of(app: &App, root: &str) -> Vec<Value> {
    let v: Vec<(String, String, i64)> = app.db.run(|c| { let mut s = c.prepare("SELECT id,meta,last_at FROM talks WHERE kind='room' AND gone=0 AND root=? ORDER BY at")?; let r = s.query_map([root], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect(); r }).unwrap_or_default();
    v.into_iter().map(|(i, m, at)| room(app, i, m, Some(root.into()), at)).collect()
}

fn has_key(app: &App, a: &str) -> bool { app.db.run(|c| c.query_row("SELECT 1 FROM message_keys WHERE address=?", [a], |_| Ok(())).optional()).ok().flatten().is_some() }
fn short(s: &str, max: usize) -> Api<&str> { if s.len() <= max { Ok(s) } else { Err(err::form("too long")) } }

#[derive(Deserialize)]
pub struct Create { id: String, kind: String, with: Option<String>, #[serde(default)] keys: HashMap<String, String>, #[serde(default)] meta: String }
/// Starting a talk that exists already hands back the one there is.
pub async fn create(State(app): S, Me(a): Me, Json(q): Json<Create>) -> Api<Json<Value>> {
    limit(&app, &a, "talk", 20)?;
    let named: Option<String> = app.db.run(|c| c.query_row("SELECT handle FROM accounts WHERE address=?", [&a], |r| r.get(0)))?;
    if named.is_none() { return Err(err::coded(409, "E_HANDLE")) }
    // The browser picks the name, because it seals the keys to it.
    let id = q.id.clone();
    if id.len() != 20 || !id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) || app.db.run(|c| c.query_row("SELECT 1 FROM talks WHERE id=?", [&id], |_| Ok(())).optional())?.is_some() { return Err(err::form("id")) }
    short(&q.meta, 8000)?;
    let put = |pair: Option<String>, root: Option<String>, people: Vec<(String, &str, &str)>, epoch: i64| -> Api<Json<Value>> {
        let known: Option<String> = match &pair { Some(p) => app.db.run(|c| c.query_row("SELECT id FROM talks WHERE pair=?", [p], |r| r.get(0)).optional())?, None => None };
        if let Some(k) = known {
            app.db.run(|c| c.execute("UPDATE members SET hidden=0, state=CASE WHEN state IN ('left','removed') THEN 'active' ELSE state END WHERE talk=? AND account=?", [&k, &a]))?;
            return Ok(Json(view(&app, &talk(&app, &k)?, Some(&a))))
        }
        if epoch == 1 { let want: HashSet<&String> = people.iter().map(|p| &p.0).collect(); if q.keys.keys().collect::<HashSet<_>>() != want || q.keys.values().any(|b| b.len() > 1000) { return Err(err::coded(409, "E_KEYS")) } }
        app.db.tx(|c| -> rusqlite::Result<()> {
            c.execute("INSERT INTO talks(id,kind,pair,root,meta,meta_epoch,epoch,last_at,by_account,at) VALUES(?,?,?,?,?,?,?,?,?,?)", params![id, q.kind, pair, root, q.meta, epoch, epoch, now(), a, now()])?;
            for (p, role, st) in &people { c.execute("INSERT INTO members(talk,account,role,state,at) VALUES(?,?,?,?,?)", params![id, p, role, st, now()])?; }
            for (p, b) in &q.keys { c.execute("INSERT INTO talk_keys VALUES(?,?,?,?,?)", params![id, epoch, p, a, b])?; }
            Ok(())
        })?;
        let t = talk(&app, &id)?;
        tell(&app, &t, "talk", json!({"id": id}));
        Ok(Json(view(&app, &t, Some(&a))))
    };
    match q.kind.as_str() {
        "dm" => {
            let to = find(&app, q.with.as_deref().unwrap_or("")).filter(|t| *t != a).ok_or_else(|| err::missing("account"))?;
            let mut p = [a.clone(), to.clone()]; p.sort();
            let pair = format!("dm:{}|{}", p[0], p[1]);
            let there = app.db.run(|c| c.query_row("SELECT 1 FROM talks WHERE pair=?", [&pair], |_| Ok(())).optional())?.is_some();
            if !there {
                if blocked(&app, &to, &a) { return Err(err::coded(403, "E_CLOSED")) }
                if blocked(&app, &a, &to) { return Err(err::coded(403, "E_UNBLOCK")) }
                let rule: String = app.db.run(|c| c.query_row("SELECT dm FROM accounts WHERE address=?", [&to], |r| r.get(0)))?;
                if rule == "none" || (rule == "followed" && !follows(&app, &to, &a)) { return Err(err::coded(403, "E_CLOSED")) }
                if !has_key(&app, &to) { return Err(err::coded(409, "E_NO_KEY")) }
            }
            let st = if follows(&app, &to, &a) { "active" } else { "request" };
            put(Some(pair), None, vec![(a.clone(), "member", "active"), (to, "member", st)], 1)
        }
        "shop" => {
            let root = q.with.clone().unwrap_or_default().to_lowercase();
            if !crate::shop::is_open(&app, &root) { return Err(err::missing("shop")) }
            let to = identity::kept(&app, &root).and_then(|x| x.0.here.into_iter().find(|h| has_key(&app, h))).ok_or_else(|| err::coded(409, "E_NO_KEY"))?;
            if to == a { return Err(err::form("self")) }
            if blocked(&app, &to, &a) { return Err(err::coded(403, "E_CLOSED")) }
            put(Some(format!("shop:{root}|{a}")), Some(root), vec![(a.clone(), "member", "active"), (to, "owner", "active")], 1)
        }
        "group" => {
            let mut people = vec![(a.clone(), "owner", "active")];
            for k in q.keys.keys().filter(|k| **k != a) { let t = find(&app, k).filter(|t| t == k && may_add(&app, &a, t)).ok_or_else(|| err::coded(403, "E_CLOSED"))?; let st = if follows(&app, &t, &a) { "active" } else { "request" }; people.push((t, "member", st)); }
            if people.len() > GROUP_MAX { return Err(err::coded(409, "E_FULL")) }
            put(None, None, people, 1)
        }
        "room" => {
            let root = identity::root_of(&app, &a).filter(|r| crate::bindings::of_root(&app, r).iter().any(|b| b.state == "ok")).ok_or_else(|| err::forbidden("authors only"))?;
            plain_meta(&q.meta)?;
            if rooms_of(&app, &root).len() >= 10 { return Err(err::coded(409, "E_FULL")) }
            put(None, Some(root), vec![(a.clone(), "owner", "active")], 0)
        }
        _ => Err(err::form("kind")),
    }
}
fn plain_meta(m: &str) -> Api<()> { let v: Value = serde_json::from_str(m).map_err(|_| err::form("meta"))?; let t = v["title"].as_str().unwrap_or(""); if t.trim().is_empty() || t.chars().count() > 30 || v["about"].as_str().unwrap_or("").chars().count() > 300 { return Err(err::form("title")) } Ok(()) }
/// Whether `by` may put `who` into a group: not when blocked, nor when `who` takes no strangers.
fn may_add(app: &App, by: &str, who: &str) -> bool {
    let rule: String = app.db.run(|c| c.query_row("SELECT dm FROM accounts WHERE address=?", [who], |r| r.get(0))).unwrap_or_else(|_| "none".into());
    has_key(app, who) && !blocked(app, who, by) && (rule == "all" || (rule == "followed" && follows(app, who, by)))
}

#[derive(Deserialize)]
pub struct Settings { meta: Option<String>, post: Option<String> }
pub async fn settings(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Settings>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    if !boss(&s) || t.kind == "dm" || t.kind == "shop" { return Err(err::forbidden("not an admin")) }
    if let Some(m) = &q.meta { short(m, 8000)?; if t.kind == "room" { plain_meta(m)? } }
    if q.post.as_deref().is_some_and(|p| p != "all" && p != "admins") { return Err(err::form("post")) }
    app.db.run(|c| c.execute("UPDATE talks SET meta=coalesce(?,meta), meta_epoch=CASE WHEN ?1 IS NULL THEN meta_epoch ELSE epoch END, post_rule=coalesce(?,post_rule) WHERE id=?", params![q.meta, q.post, id]))?;
    tell(&app, &t, "talk", json!({"id": id}));
    Ok(Json(view(&app, &talk(&app, &id)?, Some(&a))))
}

#[derive(Deserialize)]
pub struct Span { before: Option<i64>, after: Option<i64>, limit: Option<i64> }
pub async fn messages(State(app): S, Maybe(me): Maybe, Path(id): Path<String>, Query(q): Query<Span>) -> Api<Json<Value>> {
    let t = talk(&app, &id)?;
    let floor = match (&me, t.kind.as_str()) {
        (Some(m), k) => match seat(&app, &id, m) { Some(s) if s.state == "active" || s.state == "request" => s.from.max(s.cleared), _ if k == "room" => 0, _ => return Err(err::missing("talk")) },
        (None, "room") => 0,
        _ => return Err(err::auth()),
    };
    let n = q.limit.unwrap_or(60).clamp(1, 200);
    let mut v: Vec<Value> = app.db.run(|c| {
        let (sql, k) = match q.after { Some(x) => (format!("SELECT {MSG} FROM messages WHERE talk=? AND seq>? AND seq>? ORDER BY seq LIMIT ?"), x), None => (format!("SELECT {MSG} FROM messages WHERE talk=? AND seq<? AND seq>? ORDER BY seq DESC LIMIT ?"), q.before.unwrap_or(i64::MAX)) };
        let mut s = c.prepare(&sql)?; let r = s.query_map(params![id, k, floor, n], message)?.collect(); r
    })?;
    let more = v.len() as i64 == n;
    if q.after.is_none() { v.reverse() }
    let mut out = json!({"messages": v, "more": more});
    if t.kind == "room" { let who: Vec<String> = v.iter().filter_map(|m| m["from"].as_str().map(str::to_string)).collect(); out["people"] = json!(cards(&app, &who)); }
    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct Send { id: String, epoch: i64, body: String, #[serde(default)] quiet: bool }
pub async fn send(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Send>) -> Api<Json<Value>> {
    limit(&app, &a, "message", 90)?;
    let (t, s) = mine_in(&app, &id, &a)?;
    if s.state == "pending" { return Err(err::coded(403, "E_PENDING")) }
    if s.silent > now() { return Err(err::coded(403, "E_SILENT")) }
    if t.post == "admins" && !boss(&s) { return Err(err::coded(403, "E_ADMINS")) }
    if q.id.len() != 24 || !q.id.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(err::form("id")) }
    short(&q.body, if t.kind == "room" { 9000 } else { 24000 })?;
    let people = who_in(&app, &id);
    if t.kind == "dm" || t.kind == "shop" {
        let other = people.iter().find(|p| p.0 != a);
        if let Some(o) = other {
            if blocked(&app, &o.0, &a) { return Err(err::coded(403, "E_CLOSED")) }
            if blocked(&app, &a, &o.0) { return Err(err::coded(403, "E_UNBLOCK")) }
            // One message knocks; the rest wait until the door opens.
            if o.2 == "request" { let n: i64 = app.db.run(|c| c.query_row("SELECT count(*) FROM messages WHERE talk=? AND sender=?", [&id, &a], |r| r.get(0)))?; if n >= 1 { return Err(err::coded(403, "E_KNOCKED")) } }
        }
    }
    if t.kind == "room" { if !open_body(&q.body, q.quiet) { return Err(err::form("body")) } }
    else if t.stale || q.epoch != t.epoch { return Err(err::coded(409, "E_EPOCH")) }
    let done = app.db.tx(|c| -> Api<(i64, bool)> {
        if let Some(seq) = c.query_row("SELECT seq FROM messages WHERE talk=? AND id=?", [&id, &q.id], |r| r.get(0)).optional()? { return Ok((seq, false)) }
        let seq: i64 = c.query_row("UPDATE talks SET seq=seq+1, last_at=CASE WHEN ? THEN last_at ELSE ? END WHERE id=? RETURNING seq", params![q.quiet, now(), id], |r| r.get(0))?;
        c.execute("INSERT INTO messages(talk,seq,id,sender,epoch,body,quiet,at) VALUES(?,?,?,?,?,?,?,?)", params![id, seq, q.id, a, q.epoch, q.body, q.quiet, now()])?;
        if !q.quiet { c.execute("UPDATE members SET read_seq=? WHERE talk=? AND account=?", params![seq, id, a])?; c.execute("UPDATE members SET hidden=0 WHERE talk=?", [&id])?; }
        // Writing back is accepting.
        c.execute("UPDATE members SET state='active' WHERE talk=? AND account=? AND state='request'", [&id, &a])?;
        Ok((seq, true))
    })?;
    if done.1 {
        let m: Value = app.db.run(|c| c.query_row(&format!("SELECT {MSG} FROM messages WHERE talk=? AND seq=?"), params![id, done.0], message))?;
        tell(&app, &t, "message", json!({"talk": id, "message": m, "by": if t.kind == "room" { card(&app, &a) } else { Value::Null }}));
        if s.state == "request" { tell(&app, &t, "talk", json!({"id": id})) }
        if t.kind == "room" { if let Ok(v) = serde_json::from_str::<Value>(&q.body) { for h in crate::comments::mentions(v["text"].as_str().unwrap_or("")) { if let Some(to) = find(&app, &h).filter(|x| *x != a && !blocked(&app, x, &a)) { notice(&app, &to, "room-mention", json!({"from": a, "talk": id, "text": clean(v["text"].as_str().unwrap_or(""), 100)})) } } } }
    }
    Ok(Json(json!({"seq": done.0, "at": now()})))
}
/// In an open room the server can read what is said, so only words and reactions get in.
fn open_body(b: &str, quiet: bool) -> bool {
    let Ok(Value::Object(m)) = serde_json::from_str::<Value>(b) else { return false };
    let text = |k: &str, most: usize| m.get(k).and_then(Value::as_str).is_some_and(|x| !x.trim().is_empty() && x.chars().count() <= most);
    let keys = |k: &[&str]| m.keys().all(|x| k.contains(&x.as_str()));
    match m.get("t").map(|t| t.as_str()) {
        None | Some(Some("text")) => !quiet && keys(&["t", "text", "re"]) && text("text", 2000) && m.get("re").is_none_or(|_| text("re", 24)),
        Some(Some("react")) => quiet && keys(&["t", "re", "e", "off"]) && text("re", 24) && text("e", 12),
        _ => false,
    }
}
pub async fn recall(State(app): S, Me(a): Me, Path((id, m)): Path<(String, String)>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    let any = boss(&s) && (t.kind == "group" || t.kind == "room");
    let seq: Option<i64> = app.db.run(|c| c.query_row("UPDATE messages SET gone=1, body='' WHERE talk=?1 AND id=?2 AND (sender=?3 OR ?4) RETURNING seq", params![id, m, a, any], |r| r.get(0)).optional())?;
    let seq = seq.ok_or_else(|| err::forbidden("not yours"))?;
    let msg: Value = app.db.run(|c| c.query_row(&format!("SELECT {MSG} FROM messages WHERE talk=? AND seq=?"), params![id, seq], message))?;
    tell(&app, &t, "message", json!({"talk": id, "message": msg}));
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Read { seq: i64 }
pub async fn read(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Read>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    let seq = q.seq.min(t.seq);
    if seq <= s.read { return Ok(Json(json!({}))) }
    app.db.run(|c| c.execute("UPDATE members SET read_seq=? WHERE talk=? AND account=?", params![seq, id, a]))?;
    app.bus.me(&a, "read", json!({"talk": id, "by": a, "seq": seq}));
    // Reading a request does not tell the stranger it was read.
    if (t.kind == "dm" || t.kind == "shop") && s.state == "active" && receipts(&app, &a) { for (o, ..) in who_in(&app, &id) { if o != a && receipts(&app, &o) { app.bus.me(&o, "read", json!({"talk": id, "by": a, "seq": seq})) } } }
    Ok(Json(json!({})))
}
pub async fn typing(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    if s.state != "active" || t.kind == "room" { return Ok(Json(json!({}))) }
    for (o, _, st, ..) in who_in(&app, &id) { if o != a && st == "active" && !blocked(&app, &o, &a) { app.bus.me(&o, "typing", json!({"talk": id, "by": a})) } }
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Mine { pinned: Option<bool>, muted: Option<bool>, clear: Option<bool>, hidden: Option<bool> }
pub async fn mine(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Mine>) -> Api<Json<Value>> {
    let (t, _) = mine_in(&app, &id, &a)?;
    app.db.run(|c| c.execute("UPDATE members SET pinned=coalesce(?,pinned), muted=coalesce(?,muted), hidden=coalesce(?,hidden), cleared_seq=CASE WHEN ? THEN ? ELSE cleared_seq END WHERE talk=? AND account=?", params![q.pinned, q.muted, q.hidden, q.clear.unwrap_or(false), t.seq, id, a]))?;
    app.bus.me(&a, "talk", json!({"id": id}));
    Ok(Json(view(&app, &talk(&app, &id)?, Some(&a))))
}
/// Opens the door to a stranger, or to a group one was put into.
pub async fn accept(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    if s.state == "request" { app.db.run(|c| c.execute("UPDATE members SET state='active' WHERE talk=? AND account=?", [&id, &a]))?; tell(&app, &t, "talk", json!({"id": id})); }
    Ok(Json(view(&app, &talk(&app, &id)?, Some(&a))))
}
pub async fn join_public(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let t = talk(&app, &id)?;
    if t.kind != "room" { return Err(err::missing("talk")) }
    if seat(&app, &id, &a).is_some_and(|s| s.state == "removed") { return Err(err::coded(403, "E_REMOVED")) }
    app.db.run(|c| c.execute("INSERT INTO members(talk,account,state,read_seq,at) VALUES(?1,?2,'active',?3,?4) ON CONFLICT DO UPDATE SET state='active', hidden=0", params![id, a, t.seq, now()]))?;
    tell(&app, &t, "talk", json!({"id": id}));
    Ok(Json(view(&app, &t, Some(&a))))
}

// ---------- members

#[derive(Deserialize)]
pub struct Rekey { epoch: i64, keys: HashMap<String, String>, meta: String, #[serde(default)] invites: HashMap<String, Sealed> }
#[derive(Deserialize)]
pub struct Sealed { boxes: String, hint: String }
/// A new key for the talk, wrapped for everyone still in it. Any active member's browser may do
/// it when the talk is waiting for one; an admin's at any time.
pub async fn rekey(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Rekey>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    if t.kind == "room" || s.state != "active" || !(t.stale || boss(&s)) { return Err(err::forbidden("no new key now")) }
    let want: HashSet<String> = who_in(&app, &id).into_iter().filter(|p| p.2 != "pending").map(|p| p.0).collect();
    if q.epoch != t.epoch + 1 { return Err(err::coded(409, "E_EPOCH")) }
    if q.keys.keys().cloned().collect::<HashSet<_>>() != want || q.keys.values().any(|b| b.len() > 1000) { return Err(err::coded(409, "E_KEYS")) }
    short(&q.meta, 8000)?;
    app.db.tx(|c| -> Api<()> {
        if c.execute("UPDATE talks SET epoch=?, stale=0, meta=?, meta_epoch=? WHERE id=? AND epoch=?", params![q.epoch, q.meta, q.epoch, id, t.epoch])? == 0 { return Err(err::coded(409, "E_EPOCH")) }
        for (p, b) in &q.keys { c.execute("INSERT INTO talk_keys VALUES(?,?,?,?,?)", params![id, q.epoch, p, a, b])?; }
        // Links are carried over by an admin's browser, which alone knows their secrets. One that is
        // not waits until such a browser comes by; see `renew`.
        if boss(&s) { carry(c, &id, q.epoch, &q.invites)?; }
        Ok(())
    })?;
    tell(&app, &t, "talk", json!({"id": id}));
    Ok(Json(view(&app, &talk(&app, &id)?, Some(&a))))
}
fn carry(c: &rusqlite::Connection, id: &str, epoch: i64, l: &HashMap<String, Sealed>) -> rusqlite::Result<()> {
    for (i, x) in l.iter().filter(|(_, x)| x.boxes.len() < 9000 && x.hint.len() < 1000) { c.execute("UPDATE invites SET boxes=?, hint=?, epoch=? WHERE id=? AND talk=? AND gone=0", params![x.boxes, x.hint, epoch, i, id])?; }
    Ok(())
}
#[derive(Deserialize)]
pub struct Renew { epoch: i64, invites: HashMap<String, Sealed> }
/// Links made under an earlier key, sealed again under this one.
pub async fn renew(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Renew>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    if !boss(&s) { return Err(err::forbidden("not an admin")) }
    if t.stale || q.epoch != t.epoch { return Err(err::coded(409, "E_EPOCH")) }
    app.db.tx(|c| carry(c, &id, q.epoch, &q.invites))?;
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Add { keys: HashMap<String, String>, epoch: i64 }
pub async fn add(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Add>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    if t.kind != "group" || !boss(&s) { return Err(err::forbidden("not an admin")) }
    if t.stale || q.epoch != t.epoch { return Err(err::coded(409, "E_EPOCH")) }
    if who_in(&app, &id).len() + q.keys.len() > GROUP_MAX { return Err(err::coded(409, "E_FULL")) }
    for (p, b) in &q.keys {
        if !may_add(&app, &a, p) || b.len() > 1000 { return Err(err::coded(403, "E_CLOSED")) }
        let st = if follows(&app, p, &a) { "active" } else { "request" };
        app.db.tx(|c| -> rusqlite::Result<()> { c.execute("INSERT INTO members(talk,account,state,from_seq,read_seq,at) VALUES(?1,?2,?3,?4,?4,?5) ON CONFLICT DO UPDATE SET state=?3, role='member', from_seq=?4, read_seq=?4, hidden=0 WHERE state IN ('left','removed','pending')", params![id, p, st, t.seq, now()])?; c.execute("INSERT OR REPLACE INTO talk_keys VALUES(?,?,?,?,?)", params![id, t.epoch, p, a, b])?; Ok(()) })?;
    }
    tell(&app, &t, "talk", json!({"id": id}));
    Ok(Json(view(&app, &t, Some(&a))))
}
#[derive(Deserialize)]
pub struct Change { role: Option<String>, #[serde(rename = "silentUntil")] silent: Option<i64>, #[serde(default)] admit: bool, #[serde(rename = "box")] key: Option<String>, epoch: Option<i64> }
pub async fn member(State(app): S, Me(a): Me, Path((id, who)): Path<(String, String)>, Json(q): Json<Change>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    let o = seat(&app, &id, &who).ok_or_else(|| err::missing("member"))?;
    if !boss(&s) || who == a || o.role == "owner" || (o.role == "admin" && s.role != "owner") { return Err(err::forbidden("not above them")) }
    if q.admit {
        if o.state != "pending" { return Err(err::form("not waiting")) }
        if t.kind == "group" { let b = q.key.as_deref().filter(|b| b.len() <= 1000).ok_or_else(|| err::coded(409, "E_KEYS"))?; if t.stale || q.epoch != Some(t.epoch) { return Err(err::coded(409, "E_EPOCH")) } app.db.run(|c| c.execute("INSERT OR REPLACE INTO talk_keys VALUES(?,?,?,?,?)", params![id, t.epoch, who, a, b]))?; }
        app.db.run(|c| c.execute("UPDATE members SET state='active', from_seq=?1, read_seq=?1 WHERE talk=?2 AND account=?3", params![t.seq, id, who]))?;
    }
    if let Some(r) = &q.role {
        if s.role != "owner" { return Err(err::forbidden("owner only")) }
        match r.as_str() { "admin" | "member" => { app.db.run(|c| c.execute("UPDATE members SET role=? WHERE talk=? AND account=?", params![r, id, who]))?; } "owner" => { app.db.tx(|c| -> rusqlite::Result<()> { c.execute("UPDATE members SET role='admin' WHERE talk=? AND account=?", [&id, &a])?; c.execute("UPDATE members SET role='owner' WHERE talk=? AND account=?", [&id, &who])?; lone(&app, c, &t)?; Ok(()) })?; } _ => return Err(err::form("role")) }
    }
    if let Some(u) = q.silent { app.db.run(|c| c.execute("UPDATE members SET silent_until=? WHERE talk=? AND account=?", params![u, id, who]))?; }
    tell(&app, &t, "talk", json!({"id": id}));
    Ok(Json(view(&app, &talk(&app, &id)?, Some(&a))))
}
/// A room stands on an author's page only while its owner is that author.
fn lone(app: &App, c: &rusqlite::Connection, t: &Talk) -> rusqlite::Result<()> {
    let Some(r) = t.root.as_ref().filter(|_| t.kind == "room") else { return Ok(()) };
    let here: Vec<String> = c.query_row("SELECT author_json FROM roots WHERE root=?", [r], |x| x.get::<_, Option<String>>(0)).optional()?.flatten().and_then(|j| serde_json::from_str::<identity::Author>(&j).ok()).map(|a| a.here).unwrap_or_default();
    let owner: Option<String> = c.query_row("SELECT account FROM members WHERE talk=? AND role='owner' AND state='active'", [&t.id], |x| x.get(0)).optional()?;
    if !owner.is_some_and(|o| here.contains(&o)) { c.execute("UPDATE talks SET root=NULL WHERE id=?", [&t.id])?; app.bus.say(format!("author:{r}"), "author", json!({"root": r})); }
    Ok(())
}
fn go(app: &App, t: &Talk, who: &str, state: &str) -> Api<()> {
    app.db.tx(|c| -> rusqlite::Result<()> {
        let held = c.query_row("SELECT 1 FROM talk_keys k JOIN talks t ON t.id=k.talk AND t.epoch=k.epoch WHERE k.talk=? AND k.account=?", [&t.id, who], |_| Ok(())).optional()?.is_some();
        c.execute("UPDATE members SET state=?, role='member' WHERE talk=? AND account=?", [state, &t.id, who])?;
        // A new key is due when whoever left holds the present one, however they came by it.
        if t.kind == "group" && held { c.execute("UPDATE talks SET stale=1 WHERE id=?", [&t.id])?; }
        // Whoever was sent away may still have a link with a key in it.
        if state == "removed" { c.execute("UPDATE invites SET gone=1 WHERE talk=? AND approve=0", [&t.id])?; }
        let left: i64 = c.query_row("SELECT count(*) FROM members WHERE talk=? AND state='active'", [&t.id], |r| r.get(0))?;
        if left == 0 { c.execute("UPDATE talks SET gone=1 WHERE id=?", [&t.id])?; }
        else if c.query_row("SELECT count(*) FROM members WHERE talk=? AND role='owner' AND state='active'", [&t.id], |r| r.get::<_, i64>(0))? == 0 && (t.kind == "group" || t.kind == "room") {
            c.execute("UPDATE members SET role='owner' WHERE talk=?1 AND account=(SELECT account FROM members WHERE talk=?1 AND state='active' ORDER BY role='admin' DESC, at LIMIT 1)", [&t.id])?;
        }
        lone(app, c, t)?;
        Ok(())
    })?;
    app.bus.me(who, "talk", json!({"id": t.id}));
    tell(app, t, "talk", json!({"id": t.id}));
    Ok(())
}
pub async fn kick(State(app): S, Me(a): Me, Path((id, who)): Path<(String, String)>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    let o = seat(&app, &id, &who).ok_or_else(|| err::missing("member"))?;
    if !boss(&s) || who == a || o.role == "owner" || (o.role == "admin" && s.role != "owner") || t.kind == "dm" || t.kind == "shop" { return Err(err::forbidden("not above them")) }
    go(&app, &t, &who, if o.state == "pending" { "left" } else { "removed" })?;
    Ok(Json(view(&app, &talk(&app, &id)?, Some(&a))))
}
/// Leaves a group or a room. A private talk is refused (a request) or put away.
pub async fn leave(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    if t.kind == "dm" || t.kind == "shop" { app.db.run(|c| c.execute("UPDATE members SET hidden=1, cleared_seq=? WHERE talk=? AND account=?", params![t.seq, id, a]))?; app.bus.me(&a, "talk", json!({"id": id})); }
    else { let _ = s; go(&app, &t, &a, "left")? }
    Ok(Json(json!({})))
}

// ---------- links into a group

#[derive(Deserialize)]
pub struct Invite { id: String, boxes: String, hint: String, approve: bool, days: i64, uses: i64 }
/// The link carries its secret after the `#`, which browsers do not send. With it the browser
/// opens the box kept here and finds the talk's key. A link that needs approval has no key in
/// its box, only the group's name.
pub async fn invite(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Invite>) -> Api<Json<Value>> {
    let (t, s) = mine_in(&app, &id, &a)?;
    if t.kind != "group" || !boss(&s) { return Err(err::forbidden("not an admin")) }
    if t.stale { return Err(err::coded(409, "E_EPOCH")) }
    if q.id.len() != 20 || !q.id.bytes().all(|b| b.is_ascii_hexdigit()) || q.boxes.len() > 9000 || q.hint.len() > 1000 { return Err(err::form("invite")) }
    app.db.run(|c| c.execute("INSERT INTO invites(id,talk,by_account,boxes,hint,epoch,approve,expires_at,max_uses,at) VALUES(?,?,?,?,?,?,?,?,?,?)", params![q.id, id, a, q.boxes, q.hint, t.epoch, q.approve, now() + q.days.clamp(1, 365) * 86400, q.uses.clamp(1, 1000), now()])).map_err(|_| err::taken("invite"))?;
    Ok(Json(json!({})))
}
pub async fn invites(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let (_, s) = mine_in(&app, &id, &a)?;
    if !boss(&s) { return Err(err::forbidden("not an admin")) }
    let v: Vec<Value> = app.db.run(|c| { let mut s = c.prepare("SELECT id,hint,approve,expires_at,max_uses,uses,by_account,boxes,epoch FROM invites WHERE talk=? AND gone=0 AND expires_at>? ORDER BY at DESC")?; let r = s.query_map(params![id, now()], |r| Ok(json!({"id": r.get::<_, String>(0)?, "hint": r.get::<_, String>(1)?, "approve": r.get::<_, bool>(2)?, "expires": r.get::<_, i64>(3)?, "max": r.get::<_, i64>(4)?, "uses": r.get::<_, i64>(5)?, "by": r.get::<_, String>(6)?, "boxes": r.get::<_, String>(7)?, "epoch": r.get::<_, i64>(8)?})))?.collect(); r })?;
    Ok(Json(json!({"invites": v})))
}
pub async fn revoke(State(app): S, Me(a): Me, Path((id, i)): Path<(String, String)>) -> Api<Json<Value>> {
    let (_, s) = mine_in(&app, &id, &a)?;
    if !boss(&s) { return Err(err::forbidden("not an admin")) }
    app.db.run(|c| c.execute("UPDATE invites SET gone=1 WHERE id=? AND talk=?", [&i, &id]))?;
    Ok(Json(json!({})))
}
struct Inv { talk: String, boxes: String, approve: bool, epoch: i64 }
fn inv(app: &App, i: &str) -> Api<Inv> { app.db.run(|c| c.query_row("SELECT talk,boxes,approve,epoch FROM invites WHERE id=? AND gone=0 AND expires_at>? AND uses<max_uses", params![i, now()], |r| Ok(Inv { talk: r.get(0)?, boxes: r.get(1)?, approve: r.get(2)?, epoch: r.get(3)? })).optional())?.ok_or_else(|| err::missing("invite")) }
pub async fn peek(State(app): S, Maybe(me): Maybe, Path(i): Path<String>) -> Api<Json<Value>> {
    let v = inv(&app, &i)?;
    let t = talk(&app, &v.talk)?;
    let p = who_in(&app, &t.id);
    let owner = p.iter().find(|x| x.1 == "owner").map(|x| card(&app, &x.0));
    Ok(Json(json!({"talk": t.id, "boxes": v.boxes, "approve": v.approve, "waits": !v.approve && (t.stale || v.epoch != t.epoch), "epoch": t.epoch, "stale": t.stale, "people": p.iter().filter(|x| x.2 == "active").count(), "owner": owner, "in": me.and_then(|m| seat(&app, &t.id, &m)).map(|s| s.state)})))
}
#[derive(Deserialize)]
pub struct UseInvite { #[serde(rename = "box")] key: Option<String>, epoch: Option<i64> }
pub async fn use_invite(State(app): S, Me(a): Me, Path(i): Path<String>, Json(q): Json<UseInvite>) -> Api<Json<Value>> {
    limit(&app, &a, "join", 10)?;
    let v = inv(&app, &i)?;
    let t = talk(&app, &v.talk)?;
    if !has_key(&app, &a) { return Err(err::coded(409, "E_KEYS")) }
    match seat(&app, &t.id, &a).map(|s| s.state).as_deref() { Some("active" | "request") => return Ok(Json(view(&app, &t, Some(&a)))), Some("removed") => return Err(err::coded(403, "E_REMOVED")), _ => {} }
    if who_in(&app, &t.id).len() >= GROUP_MAX { return Err(err::coded(409, "E_FULL")) }
    // The box is made for one key; the talk may have taken another since the page was opened.
    if !v.approve && (t.stale || v.epoch != t.epoch || q.epoch != Some(t.epoch) || q.key.as_ref().is_none_or(|b| b.len() > 1000)) { return Err(err::coded(409, "E_EPOCH")) }
    let st = if v.approve { "pending" } else { "active" };
    app.db.tx(|c| -> rusqlite::Result<()> {
        c.execute("INSERT INTO members(talk,account,state,from_seq,read_seq,at) VALUES(?1,?2,?3,?4,?4,?5) ON CONFLICT DO UPDATE SET state=?3, role='member', from_seq=?4, read_seq=?4, hidden=0", params![t.id, a, st, t.seq, now()])?;
        if let (false, Some(b)) = (v.approve, &q.key) { c.execute("INSERT OR REPLACE INTO talk_keys VALUES(?,?,?,?,?)", params![t.id, t.epoch, a, a, b])?; }
        c.execute("UPDATE invites SET uses=uses+1 WHERE id=?", [&i])?;
        Ok(())
    })?;
    tell(&app, &t, "talk", json!({"id": t.id}));
    if v.approve { for (p, role, ..) in who_in(&app, &t.id) { if role != "member" { notice(&app, &p, "join-asked", json!({"from": a, "talk": t.id})) } } }
    Ok(Json(view(&app, &t, Some(&a))))
}

// ---------- files, sealed like the messages that point at them

pub async fn put_file(State(app): S, Me(a): Me, Path(id): Path<String>, body: Bytes) -> Api<Json<Value>> {
    limit(&app, &a, "file", 20)?;
    let (t, s) = mine_in(&app, &id, &a)?;
    if t.kind == "room" || s.state != "active" { return Err(err::forbidden("no files here")) }
    if body.is_empty() || body.len() > 25 << 20 { return Err(err::coded(413, "E_TOO_LARGE")) }
    let used: i64 = app.db.run(|c| c.query_row("SELECT coalesce(sum(size),0) FROM files WHERE by_account=? AND at>?", params![a, now() - 86400], |r| r.get(0)))?;
    if used + body.len() as i64 > 500 << 20 { return Err(err::coded(429, "E_RATE")) }
    let f = crypto::hex_encode(&crypto::random::<16>()?);
    tokio::fs::write(app.cfg.data.join("files").join(&f), &body).await.map_err(anyhow::Error::from)?;
    app.db.run(|c| c.execute("INSERT INTO files VALUES(?,?,?,?,?)", params![f, id, a, body.len() as i64, now()]))?;
    Ok(Json(json!({"file": f})))
}
pub async fn get_file(State(app): S, Me(a): Me, Path(f): Path<String>) -> Api<Response> {
    let t: String = app.db.run(|c| c.query_row("SELECT talk FROM files WHERE id=?", [&f], |r| r.get(0)).optional())?.ok_or_else(|| err::missing("file"))?;
    mine_in(&app, &t, &a)?;
    let b = tokio::fs::read(app.cfg.data.join("files").join(&f)).await.map_err(|_| err::missing("file"))?;
    Ok(([(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable")], b).into_response())
}
pub fn title_of(app: &App, id: &str) -> Option<String> { let t = talk(app, id).ok()?; serde_json::from_str::<Value>(&t.meta).ok()?["title"].as_str().map(str::to_string) }
pub fn person(app: &App, a: &str) -> Value { accounts::card(app, a) }
pub fn is_room(app: &App, id: &str) -> bool { talk(app, id).is_ok_and(|t| t.kind == "room") }
