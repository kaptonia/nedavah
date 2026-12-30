//! Accounts. An account is an address that signed a text: the address of a wallet, or of a key
//! the browser made from twelve words. The server never sees either.
use crate::db::now;
use crate::error::{self as err, Api};
use crate::identity::{self, ROLE_HERE};
use crate::resolve::clean;
use crate::web::{limit, token_hash, Me, Maybe, Visitor, S};
use crate::App;
use akhuzan_market::{crypto, eth};
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

pub fn iso(t: i64) -> String {
    let (d, s) = (t.div_euclid(86400), t.rem_euclid(86400));
    let z = d + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{day:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}
pub fn address(s: &str) -> Api<String> { eth::parse_address(s).ok_or_else(|| err::form("address")) }

/// Stores a text to be signed and hands it back with its nonce. Each can be used once.
pub fn ask(app: &App, address: &str, purpose: &str, data: Option<Value>, text: impl FnOnce(&str) -> String) -> Api<(String, String)> {
    let nonce = crypto::hex_encode(&crypto::random::<16>()?);
    let message = text(&nonce);
    app.db.run(|c| c.execute("INSERT INTO nonces VALUES(?,?,?,?,?,?)", params![nonce, address, purpose, message, data.map(|d| d.to_string()), now() + 600]))?;
    Ok((message, nonce))
}
/// Spends a nonce: the text that was asked for, and what was kept with it.
pub fn answer(app: &App, nonce: &str, purpose: &str) -> Api<(String, String, Option<Value>)> {
    let r: Option<(String, String, Option<String>)> = app.db.run(|c| c.query_row("DELETE FROM nonces WHERE nonce=? AND purpose=? AND expires_at>? RETURNING address,message,data", params![nonce, purpose, now()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional())?;
    let (a, m, d) = r.ok_or_else(|| err::coded(400, "E_STALE"))?;
    Ok((a, m, d.and_then(|d| serde_json::from_str(&d).ok())))
}
pub fn signed_by(message: &str, signature: &str, who: &str) -> bool {
    eth::parse_signature(signature).ok().and_then(|s| eth::recover_personal(message, &s).ok()).as_deref() == Some(who)
}

#[derive(Deserialize)]
pub struct Challenge { address: String }
pub async fn challenge(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Json(q): Json<Challenge>) -> Api<Json<Value>> {
    limit(&app, &ip, "sign-in", 30)?;
    let a = address(&q.address)?;
    let (o, h) = (app.cfg.origin.clone(), app.cfg.host().to_string());
    let (message, nonce) = ask(&app, &a, "login", None, |n| format!("{h} wants you to sign in with your Ethereum account:\n{}\n\nSign in to Nedavah. This signs you in only; it sends no transaction and moves no funds.\n\nURI: {o}\nVersion: 1\nChain ID: 1\nNonce: {n}\nIssued At: {}", eth::checksum(&a), iso(now())))?;
    Ok(Json(json!({"message": message, "nonce": nonce})))
}
#[derive(Deserialize)]
pub struct Login { address: String, nonce: String, signature: String, kind: String }
pub async fn login(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Json(q): Json<Login>) -> Api<Json<Value>> {
    limit(&app, &ip, "sign-in", 30)?;
    let a = address(&q.address)?;
    let kind = match q.kind.as_str() { "words" => "words", "wallet" => "wallet", _ => return Err(err::form("kind")) };
    let (who, message, _) = answer(&app, &q.nonce, "login")?;
    if who != a || !signed_by(&message, &q.signature, &a) { return Err(err::coded(403, "E_SIGNATURE")) }
    let token = crate::web::b64(&crypto::random::<32>()?);
    let new = app.db.tx(|c| -> rusqlite::Result<bool> {
        let n = c.execute("INSERT OR IGNORE INTO accounts(address,kind,created_at) VALUES(?,?,?)", params![a, kind, now()])?;
        c.execute("INSERT INTO sessions VALUES(?,?,?,?)", params![token_hash(&token), a, now(), now() + 30 * 86400])?;
        c.execute("DELETE FROM sessions WHERE address=?1 AND token NOT IN (SELECT token FROM sessions WHERE address=?1 ORDER BY created_at DESC LIMIT 20)", [&a])?;
        Ok(n > 0)
    })?;
    Ok(Json(json!({"token": token, "new": new, "me": mine(&app, &a)?})))
}
pub async fn logout(State(app): S, h: axum::http::HeaderMap) -> Api<Json<Value>> {
    if let Some(t) = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")) { app.db.run(|c| c.execute("DELETE FROM sessions WHERE token=?", [token_hash(t)]))?; }
    Ok(Json(json!({})))
}

/// How an account is shown to others.
pub fn card(app: &App, a: &str) -> Value { cards(app, &[a.to_string()]).remove(a).unwrap_or_else(|| json!({"address": a})) }
pub fn cards(app: &App, who: &[String]) -> HashMap<String, Value> {
    let mut m = HashMap::new();
    for a in who {
        if m.contains_key(a) { continue }
        let r = app.db.run(|c| c.query_row("SELECT handle,name,avatar,suspended FROM accounts WHERE address=?", [a], |r| Ok(json!({"address": a, "handle": r.get::<_, Option<String>>(0)?, "name": r.get::<_, String>(1)?, "avatar": r.get::<_, Option<String>>(2)?, "off": r.get::<_, bool>(3)?}))).optional()).ok().flatten();
        if let Some(mut v) = r {
            if let Some(root) = identity::root_of(app, a) {
                let ok: Vec<Value> = crate::bindings::of_root(app, &root).iter().filter(|b| b.state == "ok").map(crate::bindings::public).collect();
                v["root"] = json!(root);
                v["verified"] = json!(ok);
            }
            if let Some(b) = crate::badges::worn(app, a) { v["wears"] = b }
            m.insert(a.clone(), v);
        }
    }
    m
}
fn mine(app: &App, a: &str) -> Api<Value> {
    let mut v = card(app, a);
    app.db.run(|c| c.query_row("SELECT kind,bio,dm,receipts,handle_at,supports_shown,created_at,home FROM accounts WHERE address=?", [a], |r| {
        v["kind"] = json!(r.get::<_, String>(0)?); v["bio"] = json!(r.get::<_, String>(1)?); v["dm"] = json!(r.get::<_, String>(2)?); v["receipts"] = json!(r.get::<_, bool>(3)?);
        v["handleAt"] = json!(r.get::<_, Option<i64>>(4)?); v["supportsShown"] = json!(r.get::<_, bool>(5)?); v["created"] = json!(r.get::<_, i64>(6)?); v["home"] = json!(r.get::<_, String>(7)?); Ok(())
    }))?;
    v["unread"] = json!(app.db.run(|c| c.query_row("SELECT count(*) FROM notices WHERE account=? AND read=0", [a], |r| r.get::<_, i64>(0)))?);
    // What bears the name out, and the other verified names that could be had.
    let names = named(app, a);
    let h = v["handle"].as_str().unwrap_or("").to_string();
    v["handleBy"] = json!(names.iter().find(|n| n.0 == h).map(|n| &n.1));
    let mut could: Vec<&String> = names.iter().map(|n| &n.0).filter(|n| **n != h).collect();
    could.sort(); could.dedup();
    v["handles"] = json!(could.into_iter().filter(|n| standing(app, n, Some(a)).is_ok_and(|s| s != Name::Taken)).collect::<Vec<_>>());
    v["admin"] = json!(app.cfg.admins.iter().any(|x| x == a));
    v["messages"] = json!(app.db.run(|c| c.query_row("SELECT mode FROM message_keys WHERE address=?", [a], |r| r.get::<_, String>(0)).optional())?);
    Ok(v)
}
pub async fn me(State(app): S, Me(a): Me) -> Api<Json<Value>> { Ok(Json(mine(&app, &a)?)) }

#[derive(Deserialize)]
pub struct Save { name: Option<String>, bio: Option<String>, dm: Option<String>, receipts: Option<bool>, #[serde(rename = "supportsShown")] shown: Option<bool>, home: Option<String> }
pub async fn save(State(app): S, Me(a): Me, Json(q): Json<Save>) -> Api<Json<Value>> {
    if q.dm.as_deref().is_some_and(|d| !["all", "subs", "none"].contains(&d)) { return Err(err::form("dm")) }
    // Which of the two stands first on the home page.
    if q.home.as_deref().is_some_and(|h| !["picks", "subs"].contains(&h)) { return Err(err::form("home")) }
    let bio = q.bio.map(|b| b.lines().map(|l| clean(l, 300)).collect::<Vec<_>>().join("\n").trim().chars().take(500).collect::<String>());
    app.db.run(|c| c.execute("UPDATE accounts SET name=coalesce(?,name), bio=coalesce(?,bio), dm=coalesce(?,dm), receipts=coalesce(?,receipts), supports_shown=coalesce(?,supports_shown), home=coalesce(?,home) WHERE address=?", params![q.name.map(|n| clean(&n, 30)), bio, q.dm, q.receipts, q.shown, q.home, a]))?;
    Ok(Json(mine(&app, &a)?))
}

// ---------- @handles

const KEPT: &[&str] = &["nedavah", "admin", "official", "support", "zikaron", "eravon", "galeed", "akhuzan", "help", "system", "moderator", "root", "me", "settings", "messages", "about", "rules", "null", "undefined"];
pub fn good_handle(h: &str) -> bool { (3..=20).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') && h.bytes().any(|b| b.is_ascii_lowercase()) && !KEPT.contains(&h) }
/// The name a platform account would have here. A platform that goes by numbers gives none.
fn as_handle(h: &str) -> Option<String> { let h = h.trim_start_matches('@').to_lowercase().replace(['-', '.'], "_"); good_handle(&h).then_some(h) }
/// The names an account may hold for good: those of the platform accounts its identity has verified.
fn named(app: &App, a: &str) -> Vec<(String, String)> {
    let Some(root) = identity::root_of(app, a) else { return vec![] };
    crate::bindings::of_root(app, &root).into_iter().filter(|b| b.state == "ok" && b.platform != "web").filter_map(|b| Some((as_handle(&b.handle)?, b.platform))).collect()
}
fn borne_out(app: &App, a: &str, h: &str) -> Option<String> { named(app, a).into_iter().find(|n| n.0 == h).map(|n| n.1) }
#[derive(PartialEq)]
enum Name { Form, Taken, Free, /// Held for the time being by an account that has verified no such name.
    Claim(String) }
/// Anybody may use a free name for the time being. It is theirs once they have verified a platform
/// account of that name, and until then somebody who has may claim it.
fn standing(app: &App, h: &str, me: Option<&str>) -> Api<Name> {
    if !good_handle(h) { return Ok(Name::Form) }
    let by: Option<(String, bool)> = app.db.run(|c| c.query_row("SELECT address,suspended FROM accounts WHERE handle=?1 UNION ALL SELECT o.address,a.suspended FROM old_handles o JOIN accounts a ON a.address=o.address WHERE o.handle=?1 AND o.until>?2 LIMIT 1", params![h, now()], |r| Ok((r.get(0)?, r.get(1)?))).optional())?;
    Ok(match by {
        None => Name::Free,
        Some((b, _)) if Some(b.as_str()) == me => Name::Free,
        Some((b, off)) => if me.is_some_and(|m| borne_out(app, m, h).is_some()) && (off || borne_out(app, &b, h).is_none()) { Name::Claim(b) } else { Name::Taken },
    })
}
pub async fn free(State(app): S, Maybe(me): Maybe, Path(h): Path<String>) -> Api<Json<Value>> {
    let h = h.to_lowercase();
    let s = standing(&app, &h, me.as_deref())?;
    let no = match s { Name::Form => Some("form"), Name::Taken => Some("taken"), _ => None };
    Ok(Json(json!({"no": no, "claim": matches!(s, Name::Claim(_)), "by": me.as_deref().and_then(|m| borne_out(&app, m, &h))})))
}
#[derive(Deserialize)]
pub struct Handle { handle: String }
/// Changing is allowed once a week, and at any time to a name one has verified. The old name stays
/// with its owner for ninety days, so that nobody can step into it but somebody who may claim it.
pub async fn handle(State(app): S, Me(a): Me, Json(q): Json<Handle>) -> Api<Json<Value>> {
    let h = q.handle.trim().trim_start_matches('@').to_lowercase();
    let from = match standing(&app, &h, Some(&a))? { Name::Form => return Err(err::form("handle")), Name::Taken => return Err(err::taken("handle")), Name::Free => None, Name::Claim(b) => Some(b) };
    let sure = borne_out(&app, &a, &h).is_some();
    let moved = app.db.tx(|c| -> Api<Option<String>> {
        let (old, at): (Option<String>, Option<i64>) = c.query_row("SELECT handle,handle_at FROM accounts WHERE address=?", [&a], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if old.as_deref() == Some(&h) { return Ok(None) }
        if !sure && old.is_some() && at.is_some_and(|t| now() - t < 7 * 86400) { return Err(err::coded(409, "E_WAIT")) }
        // Whoever had it goes on under a name close to it, and may choose another at once.
        let mut moved = None;
        if let Some(b) = &from {
            for _ in 0..8 {
                let n = format!("{}_{}", &h[..h.len().min(15)], crypto::hex_encode(&crypto::random::<2>()?));
                if c.query_row("SELECT 1 FROM accounts WHERE handle=?1 UNION SELECT 1 FROM old_handles WHERE handle=?1", [&n], |_| Ok(())).optional()?.is_some() { continue }
                if c.execute("UPDATE accounts SET handle=?, handle_at=NULL WHERE address=? AND handle=?", params![n, b, h])? == 1 { moved = Some(n) }
                break;
            }
        }
        if let Some(o) = &old { c.execute("INSERT OR REPLACE INTO old_handles VALUES(?,?,?)", params![o, a, now() + 90 * 86400])?; }
        c.execute("DELETE FROM old_handles WHERE handle=?", [&h])?;
        c.execute("UPDATE accounts SET handle=?, handle_at=? WHERE address=?", params![h, now(), a]).map_err(|_| err::taken("handle"))?;
        Ok(moved)
    })?;
    if let (Some(b), Some(n)) = (from, moved) { notice(&app, &b, "renamed", json!({"was": h, "now": n})) }
    Ok(Json(mine(&app, &a)?))
}

pub async fn avatar(State(app): S, Me(a): Me, body: Bytes) -> Api<Json<Value>> {
    limit(&app, &a, "image", 20)?;
    let sha = picture_in(&app, &a, &body, 512)?;
    app.db.run(|c| c.execute("UPDATE accounts SET avatar=? WHERE address=?", params![sha, a]))?;
    Ok(Json(mine(&app, &a)?))
}
pub async fn no_avatar(State(app): S, Me(a): Me) -> Api<Json<Value>> { app.db.run(|c| c.execute("UPDATE accounts SET avatar=NULL WHERE address=?", [&a]))?; Ok(Json(mine(&app, &a)?)) }
pub fn decoded(body: &[u8]) -> Api<image::DynamicImage> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(body)).with_guessed_format().map_err(|_| err::form("image"))?;
    let mut l = image::Limits::default();
    l.max_image_width = Some(8000); l.max_image_height = Some(8000); l.max_alloc = Some(300 << 20);
    r.limits(l);
    // A phone writes the picture as the sensor saw it and says beside it which way is up.
    let mut d = r.into_decoder().map_err(|_| err::form("image"))?;
    let up = image::ImageDecoder::orientation(&mut d).unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(d).map_err(|_| err::form("image"))?;
    img.apply_orientation(up);
    Ok(img)
}
/// Decodes, shrinks and writes the picture anew, so nothing hidden in the file is kept.
pub fn picture_in(app: &App, by: &str, body: &[u8], side: u32) -> Api<String> {
    let img = decoded(body)?;
    let mut img = if img.width().max(img.height()) > side { img.thumbnail(side, side) } else { img }.to_rgba8();
    // What is see-through turns white, not black.
    for p in img.pixels_mut() { let a = p[3] as u32; for i in 0..3 { p[i] = ((p[i] as u32 * a + 255 * (255 - a)) / 255) as u8 } p[3] = 255 }
    let img = image::DynamicImage::ImageRgba8(img).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 84).encode_image(&img).map_err(|_| err::form("image"))?;
    let sha = crypto::hex_encode(&crypto::sha256(&out));
    app.db.run(|c| c.execute("INSERT INTO images VALUES(?,?,?,?,?,?) ON CONFLICT(sha) DO UPDATE SET at=excluded.at", params![sha, out, img.width(), img.height(), by, now()]))?;
    Ok(sha)
}
pub async fn picture(State(app): S, Path(sha): Path<String>) -> Api<Response> {
    let sha = sha.split('.').next().unwrap_or("");
    // A picture goes with the note that was taken down.
    let b: Option<Vec<u8>> = app.db.run(|c| c.query_row("SELECT bytes FROM images WHERE sha=?1 AND NOT EXISTS(SELECT 1 FROM notes n, json_each(n.pics) p WHERE n.hidden IS NOT NULL AND json_extract(p.value,'$.sha')=?1)", [sha], |r| r.get(0)).optional())?;
    let b = b.ok_or_else(|| err::missing("picture"))?;
    Ok(([(header::CONTENT_TYPE, if b.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" }), (header::CACHE_CONTROL, "public, max-age=86400")], b).into_response())
}

// ---------- notices

/// Tells an account something. Nothing reaches a person from somebody they have blocked.
pub fn notice(app: &App, to: &str, kind: &str, data: Value) { notice_of(app, to, kind, data, false) }
/// `instead`: it stands in the place of one not read yet.
pub fn notice_of(app: &App, to: &str, kind: &str, data: Value, instead: bool) {
    if let Some(f) = data["from"].as_str() {
        if blocked(app, to, f) { return }
    }
    let id = app.db.run(|c| { if c.query_row("SELECT 1 FROM accounts WHERE address=?", [to], |_| Ok(())).optional()?.is_none() { return Ok(None) } c.execute("INSERT INTO notices(account,kind,data,at) VALUES(?,?,?,?)", params![to, kind, data.to_string(), now()])?; Ok(Some(c.last_insert_rowid())) }).ok().flatten();
    if let Some(id) = id { app.bus.me(to, "notice", json!({"id": id, "kind": kind, "instead": instead})) }
}
#[derive(Deserialize)]
pub struct Before { before: Option<i64> }
pub async fn notices(State(app): S, Me(a): Me, Query(q): Query<Before>) -> Api<Json<Value>> {
    let mut v: Vec<Value> = app.db.run(|c| { let mut s = c.prepare("SELECT id,kind,data,at,read FROM notices WHERE account=? AND id<? ORDER BY id DESC LIMIT 50")?; let r = s.query_map(params![a, q.before.unwrap_or(i64::MAX)], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "data": serde_json::from_str::<Value>(&r.get::<_, String>(2)?).unwrap_or_default(), "at": r.get::<_, i64>(3)?, "read": r.get::<_, bool>(4)?})))?.collect(); r })?;
    for n in &mut v { if n["kind"] == "seat" { if let Some(c) = n["data"]["company"].as_str().map(str::to_string) { n["open"] = json!(crate::members::asked(&app, &a, &c)) } } if let Some(w) = n["data"]["from"].as_str().map(str::to_string) { n["from"] = card(&app, &w) } if let Some(w) = n["data"]["work"].as_str().map(str::to_string) { n["title"] = json!(crate::works::title(&app, &w)) } if let Some(p) = n["data"]["project"].as_str().map(str::to_string) { n["title"] = json!(crate::projects::title(&app, &p)) } }
    Ok(Json(json!({"notices": v})))
}
pub async fn notices_read(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    app.db.run(|c| c.execute("UPDATE notices SET read=1 WHERE account=?", [&a]))?;
    app.bus.me(&a, "notices-read", json!({}));
    Ok(Json(json!({})))
}

// ---------- keeping, blocking

pub async fn lists(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    let col = |sql: &str| app.db.run(|c| { let mut s = c.prepare(sql)?; let r = s.query_map([&a], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>(); r });
    let s = col("SELECT work FROM saves WHERE account=? ORDER BY at DESC")?;
    let l = col("SELECT work FROM likes WHERE account=? AND held=1 ORDER BY at DESC LIMIT 500")?;
    let p = col("SELECT DISTINCT root FROM supports WHERE account=? ORDER BY id DESC")?;
    let authors: Vec<String> = col("SELECT root FROM shelf WHERE account=? ORDER BY at DESC")?.into_iter().filter(|r| crate::bindings::joined(&app, r)).collect();
    let subs: Vec<Value> = crate::monthly::held(&app, &a).into_iter().map(|(root, project)| json!({"root": root, "project": project})).collect();
    Ok(Json(json!({"saves": s, "likes": l, "supports": p, "subs": subs, "authors": authors, "works": crate::works::cards(&app, &s)})))
}
/// Everything the account signed for, what it told authors alone included.
pub async fn stands(State(app): S, Me(a): Me) -> Api<Json<Value>> { Ok(Json(json!({"supports": crate::backers::by_account(&app, &a, true)}))) }
pub async fn shelve(State(app): S, Me(a): Me, Path(r): Path<String>) -> Api<Json<Value>> {
    let r = r.to_lowercase();
    if identity::root_of(&app, &a).as_deref() == Some(&r) { return Err(err::form("self")) }
    if !crate::bindings::joined(&app, &r) { return Err(err::missing("author")) }
    app.db.run(|c| c.execute("INSERT OR IGNORE INTO shelf VALUES(?,?,?)", params![a, r, now()]))?;
    Ok(Json(json!({})))
}
pub async fn unshelve(State(app): S, Me(a): Me, Path(r): Path<String>) -> Api<Json<Value>> { app.db.run(|c| c.execute("DELETE FROM shelf WHERE account=? AND root=?", params![a, r.to_lowercase()]))?; Ok(Json(json!({}))) }
pub fn shelved(app: &App, a: &str, root: &str) -> bool { app.db.run(|c| c.query_row("SELECT 1 FROM shelf WHERE account=? AND root=?", [a, root], |_| Ok(())).optional()).ok().flatten().is_some() }
pub async fn block(State(app): S, Me(a): Me, Path(w): Path<String>) -> Api<Json<Value>> {
    let w = address(&w)?;
    if w == a { return Err(err::form("self")) }
    app.db.run(|c| c.execute("INSERT OR IGNORE INTO blocks VALUES(?,?,?)", params![a, w, now()]))?; Ok(Json(json!({})))
}
pub async fn unblock(State(app): S, Me(a): Me, Path(w): Path<String>) -> Api<Json<Value>> { app.db.run(|c| c.execute("DELETE FROM blocks WHERE account=? AND other=?", params![a, w.to_lowercase()]))?; Ok(Json(json!({}))) }
pub async fn blocks(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    let v: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT other FROM blocks WHERE account=? ORDER BY at DESC")?; let r = s.query_map([&a], |r| r.get(0))?.collect(); r })?;
    Ok(Json(json!({"blocks": v.iter().map(|x| card(&app, x)).collect::<Vec<_>>()})))
}
pub fn blocked(app: &App, by: &str, other: &str) -> bool { app.db.run(|c| c.query_row("SELECT 1 FROM blocks WHERE account=? AND other=?", [by, other], |_| Ok(())).optional()).ok().flatten().is_some() }

// ---------- people

pub fn find(app: &App, who: &str) -> Option<String> {
    let w = who.trim().trim_start_matches('@').to_lowercase();
    if let Some(a) = eth::parse_address(&w) { return app.db.run(|c| c.query_row("SELECT address FROM accounts WHERE address=?", [&a], |r| r.get(0)).optional()).ok().flatten() }
    app.db.run(|c| c.query_row("SELECT address FROM accounts WHERE handle=?1 UNION SELECT address FROM old_handles WHERE handle=?1 AND until>?2 LIMIT 1", params![w, now()], |r| r.get(0)).optional()).ok().flatten()
}
pub async fn person(State(app): S, Maybe(me): Maybe, Path(who): Path<String>) -> Api<Json<Value>> {
    let a = find(&app, &who).ok_or_else(|| err::missing("account"))?;
    let mut v = card(&app, &a);
    let (bio, dm, shown, at): (String, String, bool, i64) = app.db.run(|c| c.query_row("SELECT bio,dm,supports_shown,created_at FROM accounts WHERE address=?", [&a], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))))?;
    v["bio"] = json!(bio);
    v["at"] = json!(crate::members::beside(&app, v["root"].as_str().unwrap_or(&a)));
    v["created"] = json!(at);
    v["mayWrite"] = json!(match (&me, dm.as_str()) { (None, _) => true, (Some(m), _) if *m == a => false, (Some(m), _) if blocked(&app, &a, m) => false, (_, "none") => false, (Some(m), "subs") => crate::monthly::tied(&app, &a, m), _ => true });
    v["blocked"] = json!(me.as_ref().is_some_and(|m| blocked(&app, m, &a)));
    v["badges"] = json!(crate::badges::kept(&app, &a));
    if shown { v["supports"] = json!(crate::backers::by_account(&app, &a, false)) }
    Ok(Json(v))
}
#[derive(Deserialize)]
pub struct Find { q: String }
pub async fn people(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Query(q): Query<Find>) -> Api<Json<Value>> {
    limit(&app, &ip, "find", 120)?;
    let w = q.q.trim().trim_start_matches('@').to_lowercase();
    if w.is_empty() { return Ok(Json(json!({"people": []}))) }
    let like = format!("%{}%", w.replace(['%', '_', '\\'], ""));
    let v: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT address FROM accounts WHERE suspended=0 AND handle IS NOT NULL AND (handle LIKE ?1 OR lower(name) LIKE ?1 OR address=?2) ORDER BY handle<>?2, length(handle) LIMIT 12")?; let r = s.query_map(params![like, w], |r| r.get(0))?.collect(); r })?;
    Ok(Json(json!({"people": v.iter().map(|x| card(&app, x)).collect::<Vec<_>>()})))
}

// ---------- the account and a Zikaron identity

#[derive(Deserialize)]
pub struct Root { root: String, role: Option<String>, address: Option<String>, signature: Option<String> }
/// The account signs that the identity may name it; the owner pastes the line into Zikaron; the
/// chain then shows both sides. The same line is made for the payout address.
pub async fn identity(State(app): S, Me(a): Me, Json(q): Json<Root>) -> Api<Json<Value>> {
    limit(&app, &a, "identity", 60)?;
    let r = crate::resolve::markers(&q.root).into_iter().next().unwrap_or_else(|| q.root.trim().to_lowercase());
    if !identity::is_root(&r) { return Err(err::form("root")) }
    let role = match q.role.as_deref() { None | Some(ROLE_HERE) => ROLE_HERE, Some("payout") => "payout", _ => return Err(err::form("role")) };
    let who = match (&q.address, role) { (Some(x), "payout") => address(x)?, _ => a.clone() };
    let (sign, line) = identity::consent_text(&r, &who, role);
    if let Some(s) = &q.signature {
        if !signed_by(&sign, s, &who) { return Err(err::coded(403, "E_SIGNATURE")) }
        return Ok(Json(json!({"line": format!("{line}{}", s.to_lowercase())})))
    }
    let au = identity::refresh(&app, &r).await.map_err(|e| err::unread(e.to_string()))?;
    let app2: Arc<App> = app.clone(); let r2 = r.clone();
    tokio::spawn(async move { crate::bindings::check_all(&app2, &r2, false).await });
    Ok(Json(json!({"root": r, "sign": sign, "post": crate::resolve::says(&r), "exists": au.since.is_some(), "mine": au.here.contains(&a), "author": crate::works::author_json(&app, &r)})))
}
