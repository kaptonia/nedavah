//! What people say under a work. In order of time; anyone reads, signed-in accounts write.
use crate::accounts::{self, cards, notice};
use crate::db::now;
use crate::error::{self as err, Api};
use crate::web::{limit, Maybe, Me, S};
use crate::works;
use axum::extract::{Path, Query, State};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Deserialize)]
pub struct Page { before: Option<i64> }
pub async fn list(State(app): S, Maybe(me): Maybe, Path(w): Path<String>, Query(q): Query<Page>) -> Api<Json<Value>> {
    let mut v: Vec<Value> = app.db.run(|c| { let mut s = c.prepare("SELECT id,account,body,reply_to,at,gone FROM comments WHERE work=? AND id<? ORDER BY id DESC LIMIT 60")?; let r = s.query_map(params![w, q.before.unwrap_or(i64::MAX)], |r| { let g: Option<String> = r.get(5)?; Ok(json!({"id": r.get::<_, i64>(0)?, "account": r.get::<_, String>(1)?, "body": if g.is_some() { String::new() } else { r.get::<_, String>(2)? }, "replyTo": r.get::<_, Option<i64>>(3)?, "at": r.get::<_, i64>(4)?, "gone": g})) })?.collect(); r })?;
    let more = v.len() == 60;
    v.reverse();
    let who: Vec<String> = v.iter().filter_map(|x| x["account"].as_str().map(str::to_string)).collect();
    let cards = cards(&app, &who);
    let author = works::author_of(&app, &w);
    for x in &mut v {
        let a = x["account"].as_str().unwrap_or("").to_string();
        x["by"] = cards.get(&a).cloned().unwrap_or_default();
        x["author"] = json!(author.is_some() && x["by"]["root"].as_str() == author.as_deref());
        x["mine"] = json!(me.as_deref() == Some(&a));
        if let Some(r) = x["replyTo"].as_i64() { let p: Option<(String, String, Option<String>)> = app.db.run(|c| c.query_row("SELECT account,body,gone FROM comments WHERE id=?", [r], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional())?; if let Some((pa, pb, g)) = p { x["reply"] = json!({"by": accounts::card(&app, &pa), "body": if g.is_some() { String::new() } else { crate::resolve::clean(&pb, 80) }, "gone": g.is_some()}) } }
    }
    Ok(Json(json!({"comments": v, "more": more})))
}

#[derive(Deserialize)]
pub struct Add { body: String, #[serde(rename = "replyTo")] reply_to: Option<i64> }
pub async fn add(State(app): S, Me(a): Me, Path(w): Path<String>, Json(q): Json<Add>) -> Api<Json<Value>> {
    limit(&app, &a, "comment", 12)?;
    let has: Option<String> = app.db.run(|c| c.query_row("SELECT handle FROM accounts WHERE address=?", [&a], |r| r.get(0)))?;
    if has.is_none() { return Err(err::coded(409, "E_HANDLE")) }
    let title = works::title(&app, &w).ok_or_else(|| err::missing("work"))?;
    let body: String = q.body.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || *c == '\n').collect::<String>().trim().to_string();
    if body.is_empty() || body.chars().count() > 2000 { return Err(err::form("body")) }
    let to: Option<String> = match q.reply_to {
        Some(r) => { let to: Option<String> = app.db.run(|c| c.query_row("SELECT account FROM comments WHERE id=? AND work=? AND gone IS NULL", params![r, w], |r| r.get(0)).optional())?; let to = to.ok_or_else(|| err::missing("comment"))?; if accounts::blocked(&app, &to, &a) { return Err(err::coded(403, "E_BLOCKED")) } Some(to) }
        None => None,
    };
    let id = app.db.run(|c| { c.execute("INSERT INTO comments(work,account,body,reply_to,at) VALUES(?,?,?,?,?)", params![w, a, body, q.reply_to, now()])?; Ok(c.last_insert_rowid()) })?;
    let mut told: HashSet<String> = HashSet::from([a.clone()]);
    if let Some(to) = to { if told.insert(to.clone()) { notice(&app, &to, "reply", json!({"from": a, "work": w, "text": crate::resolve::clean(&body, 100), "comment": id})) } }
    for m in mentions(&body) { if let Some(to) = accounts::find(&app, &m) { if !accounts::blocked(&app, &to, &a) && told.insert(to.clone()) { notice(&app, &to, "mention", json!({"from": a, "work": w, "text": crate::resolve::clean(&body, 100), "comment": id})) } } }
    if let Some(r) = works::author_of(&app, &w) { for h in crate::identity::kept(&app, &r).map(|x| x.0.here).unwrap_or_default() { if told.insert(h.clone()) { notice(&app, &h, "comment", json!({"from": a, "work": w, "text": crate::resolve::clean(&body, 100), "comment": id})) } } }
    app.bus.say(format!("work:{w}"), "comment", json!({"id": id, "work": w, "title": title}));
    Ok(Json(json!({"id": id})))
}
/// What was taken back is not to be read in a notice either.
pub fn quiet(app: &crate::App, id: i64) { let _ = app.db.run(|c| c.execute("UPDATE notices SET data=json_remove(data,'$.text') WHERE kind IN ('reply','mention','comment') AND json_extract(data,'$.comment')=?", [id])); }
pub fn mentions(t: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, _) in t.match_indices('@') {
        if t[..i].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric()) { continue }
        let h: String = t[i + 1..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>().to_lowercase();
        if accounts::good_handle(&h) && !out.contains(&h) && out.len() < 10 { out.push(h) }
    }
    out
}
/// The writer takes a line back. A line with replies leaves its place.
pub async fn remove(State(app): S, Me(a): Me, Path(id): Path<i64>) -> Api<Json<Value>> {
    let w: Option<String> = app.db.run(|c| c.query_row("UPDATE comments SET gone='self', body='' WHERE id=? AND account=? AND gone IS NULL RETURNING work", params![id, a], |r| r.get(0)).optional())?;
    let w = w.ok_or_else(|| err::forbidden("not yours"))?;
    quiet(&app, id);
    app.bus.say(format!("work:{w}"), "comment", json!({"id": id, "work": w}));
    Ok(Json(json!({})))
}
