//! Keeping this site's own house: four rules, and what is shown here is all they reach. The
//! author, the works and the money are elsewhere and stay as they are.
use crate::accounts::{card, notice};
use crate::db::now;
use crate::error::{self as err, Api};
use crate::resolve::clean;
use crate::web::{limit, Me, S};
use crate::{chat, works};
use axum::extract::{Path, State};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

pub const RULES: &[&str] = &["illegal", "impersonation", "privacy", "spam"];

#[derive(Deserialize)]
pub struct Report { kind: String, target: String, rule: String, #[serde(default)] note: String, #[serde(default)] messages: Vec<Said> }
/// A message the reporter opened and hands over: its text and its sender's signature.
#[derive(Deserialize)]
pub struct Said { talk: String, id: String, from: String, body: String, sig: String }

pub async fn report(State(app): S, Me(a): Me, Json(q): Json<Report>) -> Api<Json<Value>> {
    limit(&app, &a, "report", 6)?;
    if !RULES.contains(&q.rule.as_str()) { return Err(err::form("rule")) }
    let proof = match q.kind.as_str() {
        "work" => { let t = works::title(&app, &q.target).ok_or_else(|| err::missing("work"))?; // What was published here is taken down whole: the text that stood there is kept with the report.
            if crate::posts::is(&app, &q.target) { let mut p = crate::notes::standing(&app, &q.target).unwrap_or(json!({"title": t})); p["links"] = crate::posts::of(&app, &q.target)["links"].clone(); p } else { json!({"title": t}) } }
        "note" => crate::notes::standing(&app, &q.target).ok_or_else(|| err::missing("note"))?,
        "comment" => { let r: Option<(String, String, String)> = app.db.run(|c| c.query_row("SELECT work,account,body FROM comments WHERE id=? AND gone IS NULL", [&q.target], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional())?; let (w, f, b) = r.ok_or_else(|| err::missing("comment"))?; json!({"work": w, "from": f, "body": b}) }
        "item" => { let (t, r) = crate::shop::named(&app, &q.target).ok_or_else(|| err::missing("item"))?; json!({"title": t, "root": r}) }
        "project" => { let p = crate::projects::load(&app, &q.target).filter(|p| p.hidden.is_none()).ok_or_else(|| err::missing("project"))?; json!({"title": p.title, "root": p.root}) }
        "company" => { let t = crate::company::title(&app, &q.target).ok_or_else(|| err::missing("company"))?; json!({"title": t, "company": q.target}) }
        "badge" => { let (t, r) = crate::badges::named(&app, &q.target).ok_or_else(|| err::missing("badge"))?; json!({"title": t, "root": r}) }
        "account" => { let c = card(&app, &q.target); if c.get("handle").is_none() { return Err(err::missing("account")) } c }
        "message" => {
            if q.messages.is_empty() || q.messages.len() > 20 { return Err(err::form("messages")) }
            let mut out = vec![];
            for m in &q.messages {
                // Only what the sender really sent: the ids match and the signature is theirs.
                let there: Option<i64> = app.db.run(|c| c.query_row("SELECT at FROM messages m WHERE talk=?1 AND id=?2 AND sender=?3 AND (EXISTS(SELECT 1 FROM members WHERE talk=?1 AND account=?4) OR EXISTS(SELECT 1 FROM talks WHERE id=?1 AND kind='room'))", params![m.talk, m.id, m.from, a], |r| r.get(0)).optional())?;
                let at = there.ok_or_else(|| err::missing("message"))?;
                if chat::is_room(&app, &m.talk) { let b: String = app.db.run(|c| c.query_row("SELECT body FROM messages WHERE talk=? AND id=?", [&m.talk, &m.id], |r| r.get(0)))?; out.push(json!({"from": m.from, "at": at, "body": serde_json::from_str::<Value>(&b).unwrap_or_default()})); continue }
                if !chat::said_by(&app, &m.from, &chat::said_text(&m.talk, &m.id, &m.from, &m.body), &m.sig) { return Err(err::coded(422, "E_SIGNATURE")) }
                out.push(json!({"from": m.from, "at": at, "body": serde_json::from_str::<Value>(&m.body).unwrap_or(json!(m.body))}));
            }
            json!({"messages": out})
        }
        _ => return Err(err::form("kind")),
    };
    let target = if q.kind == "message" { q.messages[0].from.clone() } else { q.target.clone() };
    app.db.run(|c| c.execute("INSERT INTO reports(by_account,kind,target,rule,note,proof,at) VALUES(?,?,?,?,?,?,?)", params![a, q.kind, target, q.rule, clean(&q.note, 500), proof.to_string(), now()]))?;
    for m in &app.cfg.admins { notice(&app, m, "report", json!({"kind": q.kind})) }
    Ok(Json(json!({})))
}
fn admin(app: &crate::App, a: &str) -> Api<()> { if app.cfg.admins.iter().any(|x| x == a) { Ok(()) } else { Err(err::missing("page")) } }
pub async fn list(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    admin(&app, &a)?;
    let mut v: Vec<Value> = app.db.run(|c| { let mut s = c.prepare("SELECT id,by_account,kind,target,rule,note,proof,at,state FROM reports ORDER BY state<>'open', id DESC LIMIT 200")?; let r = s.query_map([], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "by": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "target": r.get::<_, String>(3)?, "rule": r.get::<_, String>(4)?, "note": r.get::<_, String>(5)?, "proof": serde_json::from_str::<Value>(&r.get::<_, String>(6)?).unwrap_or_default(), "at": r.get::<_, i64>(7)?, "state": r.get::<_, String>(8)?})))?.collect(); r })?;
    for x in &mut v {
        x["by"] = card(&app, x["by"].as_str().unwrap_or(""));
        let who = match x["kind"].as_str() { Some("comment") => x["proof"]["from"].as_str(), Some("account" | "message") => x["target"].as_str(), _ => None }.map(str::to_string);
        if let Some(w) = who { x["off"] = json!(is_off(&app, &w)); x["who"] = card(&app, &w) }
        x["down"] = json!(is_down(&app, x["kind"].as_str().unwrap_or(""), x["target"].as_str().unwrap_or("")));
    }
    Ok(Json(json!({"reports": v})))
}
#[derive(Deserialize)]
pub struct Act { act: String }
/// Whether the thing itself is off the site now; none where there is nothing to take down.
fn is_down(app: &crate::App, kind: &str, t: &str) -> Option<bool> {
    let one = |sql: &str, p: &[&str]| app.db.run(|c| c.query_row(sql, rusqlite::params_from_iter(p), |r| r.get::<_, bool>(0)).optional()).ok().flatten();
    match kind {
        "work" => one("SELECT hidden IS NOT NULL FROM works WHERE id=?", &[t]),
        "note" => one("SELECT hidden IS NOT NULL FROM notes WHERE work=?", &[t]),
        "comment" => one("SELECT gone IS NOT NULL FROM comments WHERE id=? AND coalesce(gone,'')<>'self'", &[t]),
        "project" => one("SELECT hidden IS NOT NULL FROM projects WHERE id=? AND coalesce(hidden,'')<>'author'", &[t]),
        "company" => one("SELECT hidden IS NOT NULL FROM companies WHERE address=?", &[t]),
        "badge" => one("SELECT hidden IS NOT NULL FROM badges WHERE id=?", &[t]),
        "item" => one("SELECT EXISTS(SELECT 1 FROM items_hidden WHERE id=?)", &[t]),
        _ => None,
    }
}
fn is_off(app: &crate::App, a: &str) -> bool { app.db.run(|c| c.query_row("SELECT suspended FROM accounts WHERE address=?", [a], |r| r.get(0)).optional()).ok().flatten().unwrap_or(false) }

/// The accounts of whoever made the thing.
fn whose(app: &crate::App, kind: &str, t: &str, proof: &Value) -> Vec<String> {
    let of = |root: Option<String>| root.and_then(|r| crate::identity::kept(app, &r)).map(|a| a.0.here).unwrap_or_default();
    match kind {
        "work" | "note" => of(works::author_of(app, t).or_else(|| app.db.run(|c| c.query_row("SELECT root FROM notes WHERE work=?", [t], |r| r.get(0)).optional()).ok().flatten())),
        "comment" => proof["from"].as_str().map(str::to_string).into_iter().collect(),
        "item" | "project" | "badge" => of(proof["root"].as_str().map(str::to_string)),
        _ => vec![],
    }
}
/// Where it stands, for a link.
fn at(kind: &str, t: &str, proof: &Value) -> Value {
    let root = proof["root"].as_str().unwrap_or("");
    match kind { "work" | "note" => json!(format!("/w/{t}")), "comment" => json!(format!("/w/{}#talk", proof["work"].as_str().unwrap_or(""))), "item" => json!(format!("/a/{root}/shop/{t}")), "project" => json!(format!("/p/{t}")), _ => Value::Null }
}
/// `down` and `up` are about the thing, `suspend` and `unsuspend` about who wrote it. Each is
/// kept where it takes effect, so undoing one touches nothing else and two reports about one
/// thing cannot disagree. `keep` only closes the report.
pub async fn act(State(app): S, Me(a): Me, Path(id): Path<i64>, Json(q): Json<Act>) -> Api<Json<Value>> {
    admin(&app, &a)?;
    let (kind, target, rule, proof): (String, String, String, String) = app.db.run(|c| c.query_row("SELECT kind,target,rule,proof FROM reports WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional())?.ok_or_else(|| err::missing("report"))?;
    let proof: Value = serde_json::from_str(&proof).unwrap_or_default();
    let who = match kind.as_str() { "comment" => proof["from"].as_str().map(str::to_string), "account" | "message" => Some(target.clone()), _ => None };
    let hide = (q.act == "down").then_some(rule.as_str());
    match (q.act.as_str(), kind.as_str()) {
        ("down" | "up", "work") => { app.db.run(|c| c.execute("UPDATE works SET hidden=? WHERE id=?", params![hide, target]))?; app.bus.say(format!("work:{target}"), "work", json!({"id": target})) }
        ("down" | "up", "note") => { app.db.run(|c| c.execute("UPDATE notes SET hidden=? WHERE work=?", params![hide, target]))?; app.bus.say(format!("work:{target}"), "work", json!({"id": target})) }
        ("down" | "up", "comment") => { if hide.is_some() { if let Ok(n) = target.parse() { crate::comments::quiet(&app, n) } } let w: Option<String> = app.db.run(|c| c.query_row("UPDATE comments SET gone=? WHERE id=? AND coalesce(gone,'')<>'self' RETURNING work", params![hide, target], |r| r.get(0)).optional())?; if let Some(w) = w { app.bus.say(format!("work:{w}"), "comment", json!({"work": w})) } }
        ("down" | "up", "item") => { app.db.run(|c| if hide.is_some() { c.execute("INSERT OR REPLACE INTO items_hidden VALUES(?,?)", [&target, &rule]) } else { c.execute("DELETE FROM items_hidden WHERE id=?", [&target]) })?; if let Some((_, r)) = crate::shop::named(&app, &target) { app.bus.say(format!("shop:{r}"), "shop", json!({"root": r})) } }
        ("down" | "up", "project" | "badge") => { let sql = if kind == "badge" { "UPDATE badges SET hidden=? WHERE id=? RETURNING root" } else { "UPDATE projects SET hidden=? WHERE id=? AND coalesce(hidden,'')<>'author' RETURNING root" }; let r: Option<String> = app.db.run(|c| c.query_row(sql, params![hide, target], |r| r.get(0)).optional())?; if let Some(r) = r { app.bus.say(format!("author:{r}"), "author", json!({"root": r})) } }
        ("down" | "up", "company") => { app.db.run(|c| c.execute("UPDATE companies SET hidden=? WHERE address=?", params![hide, target]))?; app.bus.say(format!("author:{target}"), "author", json!({"root": target})) }
        ("suspend", _) => { let w = who.clone().ok_or_else(|| err::form("no account"))?; if app.cfg.admins.contains(&w) { return Err(err::form("an admin")) } app.db.run(|c| c.execute("UPDATE accounts SET suspended=1 WHERE address=?", [&w]))?; notice(&app, &w, "suspended", json!({"rule": rule})) }
        ("unsuspend", _) => { let w = who.clone().ok_or_else(|| err::form("no account"))?; app.db.run(|c| c.execute("UPDATE accounts SET suspended=0 WHERE address=?", [&w]))?; }
        ("keep", _) => {}
        _ => return Err(err::form("act")),
    }
    if matches!(q.act.as_str(), "down" | "up") { for h in whose(&app, &kind, &target, &proof) { notice(&app, &h, "house", json!({"act": q.act, "kind": kind, "title": proof["title"], "rule": rule, "href": at(&kind, &target, &proof)})) } }
    if q.act == "unsuspend" { if let Some(w) = &who { notice(&app, w, "unsuspended", json!({})) } }
    app.db.run(|c| c.execute("UPDATE reports SET state='done', done_at=? WHERE id=?", params![now(), id]))?;
    Ok(Json(json!({})))
}
