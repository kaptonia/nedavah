//! What an author writes beside a work, with up to ten pictures, and the two marks a reader can
//! leave on it: a like and a save. The work itself stays on its platform.
use crate::accounts::{self, notice_of};
use crate::db::now;
use crate::error::{self as err, Api};
use crate::web::{limit, Me, S};
use crate::{identity, works, App};
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub const LONG: usize = 20_000;
pub const PICS: usize = 10;

/// The pictures a text shows, in order, each once. A picture is written `![caption](pic:<16 hex>)`.
fn shown(body: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for p in body.split("](pic:").skip(1) {
        if let Some((id, _)) = p.split_once(')') { if id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) && !v.iter().any(|x| x == id) { v.push(id.into()) } }
    }
    v
}
/// Line breaks and tabs stay; what cannot be seen and turns text around does not.
fn tidy(t: &str) -> String { t.replace("\r\n", "\n").chars().filter(|c| matches!(c, '\n' | '\t') || !(c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))).collect::<String>().trim_end().to_string() }
/// The first words, without their markup, for a list or a link preview.
fn first(body: &str) -> String {
    let mut out = String::new();
    let mut code = false;
    for l in body.lines() {
        let l = l.trim();
        if l.starts_with("```") { code = !code; continue }
        if code || l.is_empty() || l.starts_with('|') || l.chars().all(|c| matches!(c, '-' | '*' | '_' | ' ')) { continue }
        let l = l.trim_start_matches(['#', '>', ' ']);
        let l = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")).unwrap_or(l);
        let mut s = String::new();
        let mut rest = l;
        // A picture is left out, a link is its words.
        while let Some(i) = rest.find('[') {
            let Some(j) = rest[i..].find("](").map(|j| i + j) else { break };
            let Some(k) = rest[j..].find(')').map(|k| j + k) else { break };
            let pic = rest[..i].ends_with('!');
            s += if pic { &rest[..i - 1] } else { &rest[..i] };
            if !pic { s += &rest[i + 1..j] }
            rest = &rest[k + 1..];
        }
        s += rest;
        let s = s.replace(['*', '`', '~'], "");
        if s.trim().is_empty() { continue }
        if !out.is_empty() { out.push(' ') }
        out += s.trim();
        if out.chars().count() > 100 { break }
    }
    if out.chars().count() > 100 { out = out.chars().take(99).collect::<String>() + "…" }
    out
}

struct Note { root: String, body: String, pics: Value, at: i64, edited: Option<i64>, hidden: Option<String> }
fn load(app: &App, work: &str) -> Option<Note> {
    app.db.run(|c| c.query_row("SELECT root,body,pics,at,edited,hidden FROM notes WHERE work=?", [work], |r| Ok(Note { root: r.get(0)?, body: r.get(1)?, pics: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(), at: r.get(3)?, edited: r.get(4)?, hidden: r.get(5)? })).optional()).ok().flatten()
}
/// The note for the work's page. Taken down, only its author is told so. What an earlier author
/// of the account wrote is not the present one's.
pub fn of(app: &App, work: &str, root: &str, own: bool) -> Value {
    match load(app, work).filter(|n| n.root == root) {
        Some(Note { hidden: Some(rule), .. }) => if own { json!({"hidden": rule}) } else { Value::Null },
        Some(n) => json!({"body": n.body, "pics": n.pics, "at": n.at, "edited": n.edited}),
        None => Value::Null,
    }
}
/// For lists: its first words, and its first picture for a work that has none of its own.
pub fn glance(app: &App, work: &str, root: &str) -> Option<(String, Option<String>)> { load(app, work).filter(|n| n.root == root && n.hidden.is_none()).map(|n| (first(&n.body), n.pics[0]["sha"].as_str().map(|s| format!("/avatars/{s}.jpg")))) }
/// For a report: what stood there when it was made.
pub fn standing(app: &App, work: &str) -> Option<Value> { let t = works::title(app, work)?; load(app, work).filter(|n| n.hidden.is_none()).map(|n| json!({"title": t, "body": n.body, "pics": n.pics})) }

#[derive(Deserialize)]
pub struct Write { body: String }
pub async fn write(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Write>) -> Api<Json<Value>> {
    limit(&app, &a, "note", 20)?;
    if works::title(&app, &id).is_none() { return Err(err::missing("work")) }
    let root = works::author_of(&app, &id).filter(|r| identity::root_of(&app, &a).as_deref() == Some(r)).ok_or_else(|| err::forbidden("not the author"))?;
    let body = tidy(&q.body);
    if body.chars().count() > LONG { return Err(err::coded(422, "E_LONG")) }
    if body.trim().is_empty() {
        // What the site took down is not cleared by emptying it.
        app.db.run(|c| c.execute("DELETE FROM notes WHERE work=? AND (hidden IS NULL OR root<>?)", [&id, &root]))?;
    } else {
        let ids = shown(&body);
        if ids.len() > PICS { return Err(err::coded(422, "E_PICTURES")) }
        let mut pics = vec![];
        for p in &ids {
            // By range, so that the key is used.
            let x: Option<Value> = app.db.run(|c| c.query_row("SELECT sha,w,h FROM images WHERE sha>=?1 AND sha<?1||'g'", [p], |r| Ok(json!({"id": p, "sha": r.get::<_, String>(0)?, "w": r.get::<_, i64>(1)?, "h": r.get::<_, i64>(2)?}))).optional())?;
            pics.push(x.ok_or_else(|| err::coded(422, "E_PICTURE_GONE"))?);
        }
        app.db.run(|c| c.execute("INSERT INTO notes(work,root,body,pics,at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(work) DO UPDATE SET body=?3, pics=?4, edited=CASE WHEN root=?2 THEN ?5 END, at=CASE WHEN root=?2 THEN at ELSE ?5 END, hidden=CASE WHEN root=?2 THEN hidden END, root=?2", params![id, root, body, json!(pics).to_string(), now()]))?;
    }
    app.bus.say(format!("work:{id}"), "work", json!({"id": id}));
    Ok(Json(json!({"note": of(&app, &id, &root, true)})))
}
pub async fn picture(State(app): S, Me(a): Me, body: Bytes) -> Api<Json<Value>> {
    limit(&app, &a, "note-picture", 30)?;
    if identity::root_of(&app, &a).filter(|r| crate::bindings::joined(&app, r)).is_none() { return Err(err::coded(403, "E_NOT_AUTHOR")) }
    let sha = accounts::picture_in(&app, &a, &body, 1600)?;
    let (w, h): (i64, i64) = app.db.run(|c| c.query_row("SELECT w,h FROM images WHERE sha=?", [&sha], |r| Ok((r.get(0)?, r.get(1)?))))?;
    Ok(Json(json!({"id": &sha[..16], "sha": sha, "w": w, "h": h})))
}
/// Pictures nothing shows any more are deleted; a week is left for a draft to be finished.
pub fn sweep(app: &App) {
    let _ = app.db.run(|c| c.execute("DELETE FROM images WHERE at<? AND sha NOT IN (SELECT avatar FROM accounts WHERE avatar IS NOT NULL UNION SELECT cover FROM projects WHERE cover IS NOT NULL UNION SELECT pic FROM badges WHERE pic IS NOT NULL UNION SELECT json_extract(p.value,'$.sha') FROM notes n, json_each(n.pics) p UNION SELECT json_extract(p.value,'$.sha') FROM reports r, json_each(r.proof,'$.pics') p WHERE r.kind='note' AND r.state='open')", [now() - 7 * 86400]));
}

// ---------- likes and saves

pub fn counts(app: &App, id: &str) -> (i64, i64) { app.db.run(|c| c.query_row("SELECT (SELECT count(*) FROM likes WHERE work=?1 AND held=1),(SELECT count(*) FROM saves WHERE work=?1)", [id], |r| Ok((r.get(0)?, r.get(1)?)))).unwrap_or((0, 0)) }
pub fn liked(app: &App, me: &str, id: &str) -> bool { app.db.run(|c| c.query_row("SELECT held FROM likes WHERE account=? AND work=?", [me, id], |r| r.get(0)).optional()).ok().flatten().unwrap_or(false) }
fn told(app: &App, id: &str) -> Json<Value> { let (l, s) = counts(app, id); let v = json!({"id": id, "likes": l, "saves": s}); app.bus.say(format!("work:{id}"), "marks", v.clone()); Json(v) }

pub async fn like(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    limit(&app, &a, "mark", 60)?;
    if works::title(&app, &id).is_none() { return Err(err::missing("work")) }
    // The row stays when a like is taken back, so that its author hears of it once.
    let new = app.db.tx(|c| -> rusqlite::Result<bool> { let n = c.execute("INSERT OR IGNORE INTO likes(account,work,at,held) VALUES(?,?,?,1)", params![a, id, now()])?; if n == 0 { c.execute("UPDATE likes SET held=1 WHERE account=? AND work=?", [&a, &id])?; } Ok(n > 0) })?;
    if new && !works::is_author(&app, &a, &id) { if let Some(r) = works::author_of(&app, &id) { for h in identity::kept(&app, &r).map(|x| x.0.here).unwrap_or_default() { tell(&app, &h, &a, &id) } } }
    Ok(told(&app, &id))
}
/// Likes of one work that have not been read yet are one notice.
fn tell(app: &Arc<App>, to: &str, from: &str, work: &str) {
    if accounts::blocked(app, to, from) { return }
    let old: Option<String> = app.db.run(|c| c.query_row("DELETE FROM notices WHERE account=? AND kind='like' AND read=0 AND json_extract(data,'$.work')=? RETURNING data", [to, work], |r| r.get(0)).optional()).ok().flatten();
    let n = old.as_ref().and_then(|d| serde_json::from_str::<Value>(d).ok()).and_then(|d| d["n"].as_i64()).unwrap_or(0) + 1;
    notice_of(app, to, "like", json!({"from": from, "work": work, "n": n}), old.is_some());
}
pub async fn unlike(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> { limit(&app, &a, "mark", 60)?; app.db.run(|c| c.execute("UPDATE likes SET held=0 WHERE account=? AND work=?", [&a, &id]))?; Ok(told(&app, &id)) }
pub async fn keep(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    limit(&app, &a, "mark", 60)?;
    if works::title(&app, &id).is_none() { return Err(err::missing("work")) }
    app.db.run(|c| c.execute("INSERT OR IGNORE INTO saves VALUES(?,?,?)", params![a, id, now()]))?;
    Ok(told(&app, &id))
}
pub async fn unkeep(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> { limit(&app, &a, "mark", 60)?; app.db.run(|c| c.execute("DELETE FROM saves WHERE account=? AND work=?", [&a, &id]))?; Ok(told(&app, &id)) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pictures_and_first_words() {
        assert_eq!(shown("a ![x](pic:0123456789abcdef) ![](pic:0123456789abcdef) ![](pic:zz) [y](pic:fedcba9876543210)"), ["0123456789abcdef", "fedcba9876543210"]);
        assert_eq!(first("# 起因\n\n![图](pic:0123456789abcdef)\n\n外婆留下**一张**[船票](https://a.example)。\n```\ncode\n```\n- 其一"), "起因 外婆留下一张船票。 其一");
        assert_eq!(first(&"长".repeat(300)).chars().count(), 100);
        assert_eq!(first("[a](b ![c"), "[a](b ![c");
        assert_eq!(tidy("a\r\nb\u{202e}\u{7}\n\n"), "a\nb");
    }
}
