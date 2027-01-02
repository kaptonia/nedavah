//! Works and their authors as the pages show them.
use crate::accounts::{self, card};
use crate::bindings::{self, Binding};
use crate::db::now;
use crate::error::{self as err, Api};
use crate::identity;
use crate::resolve::{self, clean, find_link, Found, Miss, Work};
use crate::web::{limit, Maybe, Me, Visitor, S};
use crate::posts::HERE;
use crate::App;
use akhuzan_market::crypto::{hex_encode, sha256};
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub fn work_id(url: &str) -> String { hex_encode(&sha256(url.as_bytes())[..8]) }
fn save(app: &App, w: &Work, by: Option<&str>) -> Api<String> {
    let id = work_id(&w.url);
    app.db.run(|c| c.execute("INSERT INTO works(id,url,platform,kind,handle,stable_id,author_name,title,title_by,published_at,precision,thumb,repost,source,added_by,added_at,fetched_at)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?16) ON CONFLICT(id) DO UPDATE SET platform=?3, kind=?4, handle=?5, stable_id=?6, author_name=?7, title=?8, published_at=coalesce(?10,published_at), precision=CASE WHEN ?10 IS NULL THEN precision ELSE ?11 END, thumb=?12, repost=?13, fetched_at=?16, gone_at=NULL WHERE ?14<>'reader' AND (platform=?3 OR platform='web')",
        params![id, w.url, w.platform, w.kind, w.handle, w.stable_id, w.author_name.as_deref().map(|a| clean(a, 100)), w.title, if w.source == "reader" { "reader" } else { "platform" }, w.published_at, w.precision, w.thumb, w.repost, w.source, by, now()]))?;
    Ok(id)
}

#[derive(Deserialize)]
pub struct Open { text: String }
/// A reader pastes a link or an identity: the work or the author, when they are here. Nothing is
/// put up by looking.
pub async fn open(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Json(q): Json<Open>) -> Api<Json<Value>> {
    limit(&app, &ip, "open", 30)?;
    let none = || err::coded(404, "E_NOT_HERE");
    let root = resolve::markers(&q.text).into_iter().next().or_else(|| Some(q.text.trim().to_lowercase()).filter(|t| identity::is_root(t)));
    if let (Some(r), None) = (root, find_link(&q.text)) { return if bindings::joined(&app, &r) { Ok(Json(json!({"author": r}))) } else { Err(none()) } }
    let u = find_link(&q.text).ok_or_else(|| err::coded(400, "E_NOT_LINK"))?;
    if u.host_str() == url::Url::parse(&app.cfg.origin).ok().and_then(|o| o.host_str().map(str::to_string)).as_deref() { return Err(err::coded(400, "E_OWN")) }
    // X shows nobody's page to a site; the name in the address is enough to find who verified it.
    if let Some(resolve::Target::XProfile(h)) = resolve::target(&u) { return bindings::verified(&app, "x", Some(&h.to_lowercase()), None).map(|b| Json(json!({"author": b.root}))).ok_or_else(none) }
    let here = |id: String| if title(&app, &id).is_some() { Some(Json(json!({"work": id}))) } else { None };
    if let Some(x) = here(work_id(u.as_str())) { return Ok(x) }
    match app.resolver.find(&u).await {
        Ok(Found::Work(w)) => here(work_id(&w.url)).ok_or_else(none),
        Ok(Found::Profile(p)) => bindings::verified(&app, p.platform, Some(&p.handle), p.stable_id.as_deref()).map(|b| Json(json!({"author": b.root}))).ok_or_else(none),
        Err(Miss::NotALink) => Err(err::coded(400, "E_NOT_LINK")),
        Err(Miss::Gone) => Err(err::coded(404, "E_GONE")),
        Err(Miss::Unread(_)) => Err(err::unread("platform")),
    }
}

/// On the way to becoming an author: how the platform names the account behind a page. Nothing is
/// kept.
pub async fn whose(State(app): S, Me(a): Me, Json(q): Json<Post>) -> Api<Json<Value>> {
    limit(&app, &a, "whose", 20)?;
    let u = find_link(&q.url).ok_or_else(|| err::coded(400, "E_NOT_LINK"))?;
    match app.resolver.find(&u).await { Ok(Found::Profile(p)) => Ok(Json(json!({"platform": p.platform, "handle": p.handle, "display": p.display}))), Ok(Found::Work(_)) => Err(err::coded(422, "E_PROFILE")), Err(Miss::NotALink) => Err(err::coded(400, "E_NOT_LINK")), Err(Miss::Gone) => Err(err::coded(404, "E_NO_PAGE")), Err(Miss::Unread(_)) => Err(err::unread("platform")) }
}

#[derive(Deserialize)]
pub struct Post { url: String }
/// An author puts up a work of their own: the platform has to say that it was published by an
/// account verified as theirs.
pub async fn post(State(app): S, Me(a): Me, Json(q): Json<Post>) -> Api<Json<Value>> {
    limit(&app, &a, "post", 20)?;
    let root = identity::root_of(&app, &a).filter(|r| bindings::joined(&app, r)).ok_or_else(|| err::coded(403, "E_NOT_AUTHOR"))?;
    let u = find_link(&q.url).ok_or_else(|| err::coded(400, "E_NOT_LINK"))?;
    let id = take(&app, &a, &root, &u).await?;
    Ok(Json(json!({"work": id})))
}
async fn take(app: &Arc<App>, me: &str, root: &str, u: &url::Url) -> Api<String> {
    let w = match app.resolver.find(u).await { Ok(Found::Work(w)) => w, Ok(Found::Profile(_)) => return Err(err::coded(422, "E_WORK_LINK")), Err(Miss::NotALink) => return Err(err::coded(400, "E_NOT_LINK")), Err(Miss::Gone) => return Err(err::coded(404, "E_GONE")), Err(Miss::Unread(_)) => return Err(err::unread("platform")) };
    let theirs = w.handle.as_deref().and_then(|h| bindings::verified(app, w.platform, Some(h), w.stable_id.as_deref())).is_some_and(|b| b.root == root);
    if !theirs { return Err(err::coded(403, "E_NOT_YOURS")) }
    let id = save(app, &w, Some(me))?;
    // Up again after its author took it down; what the site took down stays down.
    app.db.run(|c| c.execute("UPDATE works SET hidden=NULL WHERE id=? AND hidden='author'", [&id]))?;
    // Works that named it by its address now stand under it.
    let from: Vec<String> = app.db.run(|c| { let mut s = c.prepare("DELETE FROM outside WHERE url=? RETURNING work")?; let r = s.query_map([&w.url], |r| r.get(0))?.collect(); r })?;
    for f in &from { app.db.run(|c| c.execute("INSERT OR IGNORE INTO links(kind,work,other,by_account,by_author,at) SELECT 'from',id,?2,added_by,1,?3 FROM works WHERE id=?1", params![f, id, now()]))?; app.bus.say(format!("work:{f}"), "work", json!({"id": f})) }
    app.bus.say(format!("author:{root}"), "author", json!({"root": root}));
    app.bus.say(format!("work:{id}"), "work", json!({"id": id}));
    Ok(id)
}
/// Its author takes a work off this site.
pub async fn withdraw(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let root = author_of(&app, &id).filter(|r| identity::root_of(&app, &a).as_deref() == Some(r)).ok_or_else(|| err::forbidden("not the author"))?;
    app.db.run(|c| c.execute("UPDATE works SET hidden='author' WHERE id=? AND hidden IS NULL", [&id]))?;
    if crate::posts::is(&app, &id) && load(&app, &id).is_some_and(|r| r.hidden.as_deref() == Some("author")) { crate::posts::erase(&app, &id)?; crate::pictures::sweep(&app); }
    app.bus.say(format!("author:{root}"), "author", json!({"root": root}));
    app.bus.say(format!("work:{id}"), "work", json!({"id": id}));
    Ok(Json(json!({})))
}

const COLS: &str = "id,url,platform,kind,handle,stable_id,author_name,title,title_by,published_at,precision,thumb,repost,source,topics,added_by,added_at,fetched_at,gone_at,hidden";
struct Row { v: Value, platform: String, handle: Option<String>, stable: Option<String>, hidden: Option<String> }
fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    let topics: String = r.get(14)?;
    Ok(Row { platform: r.get(2)?, handle: r.get(4)?, stable: r.get(5)?, hidden: r.get(19)?, v: json!({"id": r.get::<_, String>(0)?, "url": r.get::<_, String>(1)?, "platform": r.get::<_, String>(2)?, "kind": r.get::<_, String>(3)?, "handle": r.get::<_, Option<String>>(4)?, "authorName": r.get::<_, Option<String>>(6)?,
        "title": r.get::<_, String>(7)?, "titleBy": r.get::<_, String>(8)?, "published": r.get::<_, Option<i64>>(9)?, "precision": r.get::<_, String>(10)?, "thumb": r.get::<_, Option<String>>(11)?, "repost": r.get::<_, Option<bool>>(12)?, "source": r.get::<_, String>(13)?,
        "topics": serde_json::from_str::<Value>(&topics).unwrap_or_default(), "added": r.get::<_, i64>(16)?, "fetched": r.get::<_, i64>(17)?, "gone": r.get::<_, Option<i64>>(18)?}) })
}
fn load(app: &App, id: &str) -> Option<Row> { app.db.run(|c| c.query_row(&format!("SELECT {COLS} FROM works WHERE id=?"), [id], row).optional()).ok().flatten() }
/// A work is here while it is not taken down and its author is verified.
fn here(app: &App, r: &Row) -> bool { r.hidden.is_none() && r.author(app).is_some() }
pub fn title(app: &App, id: &str) -> Option<String> { load(app, id).filter(|r| here(app, r)).and_then(|r| r.v["title"].as_str().map(str::to_string)) }
/// The identity that verifiably published a work.
pub fn author_of(app: &App, id: &str) -> Option<String> { load(app, id)?.author(app).map(|b| b.root) }
impl Row { fn author(&self, app: &App) -> Option<Binding> {
    // Published here: whoever wrote it, as long as one of their accounts is verified.
    if self.platform == HERE { return bindings::of_root(app, self.handle.as_deref()?).into_iter().find(|b| b.state == "ok") }
    // By name alone, on a platform that gives no numbers: once the work is gone there, nobody
    // can say any more whose name it was.
    if self.by_name() && !self.v["gone"].is_null() { return None }
    bindings::verified(app, &self.platform, Some(self.handle.as_deref()?), self.stable.as_deref())
} fn by_name(&self) -> bool { self.stable.is_none() && self.platform != "web" } }
/// Where a work was published, for reading it anew.
pub fn source(app: &App, id: &str) -> Option<(bool, Option<Binding>, i64)> { let r = load(app, id)?; let b = r.author(app); Some((r.by_name(), b, r.v["fetched"].as_i64().unwrap_or(0))) }
/// Reads the work on its platform again. Its page here stays the same page, and whoever the
/// platform now says published it is its author.
pub async fn reread(app: &Arc<App>, id: &str) -> Result<(), Miss> {
    if load(app, id).is_some_and(|r| r.platform == HERE) { return Ok(()) }
    let u = load(app, id).and_then(|r| r.v["url"].as_str().and_then(find_link)).ok_or(Miss::NotALink)?;
    let gone = || { let _ = app.db.run(|c| c.execute("UPDATE works SET gone_at=coalesce(gone_at,?1), fetched_at=?1 WHERE id=?2", params![now(), id])); Err(Miss::Gone) };
    match app.resolver.find(&u).await {
        // What was read as a plain page may turn out to be a platform's; never the other way.
        Ok(Found::Work(x)) => { let n = app.db.run(|c| c.execute("UPDATE works SET handle=?1, stable_id=?2, author_name=?3, title=?4, thumb=?5, repost=?6, fetched_at=?7, gone_at=NULL, platform=?9, kind=?10 WHERE id=?8 AND (platform=?9 OR platform='web') AND source<>'reader'", params![x.handle, x.stable_id, x.author_name.as_deref().map(|a| clean(a, 100)), x.title, x.thumb, x.repost, now(), id, x.platform, x.kind])).unwrap_or(0); if n == 0 { Err(Miss::Unread("read as something else".into())) } else { Ok(()) } }
        Ok(_) | Err(Miss::Gone) => gone(),
        Err(e) => Err(e),
    }
}
/// Whether this site account is the author of the work.
pub fn is_author(app: &App, me: &str, id: &str) -> bool { author_of(app, id).is_some_and(|r| identity::root_of(app, me).as_deref() == Some(&r)) }
fn brief(app: &App, r: &Row) -> Value {
    let mut v = r.v.clone();
    if let Some(b) = r.author(app) { v["root"] = json!(b.root); v["authorName"] = json!(identity::kept(app, &b.root).and_then(|a| a.0.name).or(b.display)); if let Some((l, p)) = crate::notes::glance(app, r.v["id"].as_str().unwrap_or(""), &b.root) { if !l.is_empty() { v["line"] = json!(l) } if v["thumb"].is_null() { v["picture"] = json!(p) } } }
    v
}
pub fn cards(app: &App, ids: &[String]) -> HashMap<String, Value> { ids.iter().filter_map(|i| load(app, i).filter(|r| here(app, r)).map(|r| (i.clone(), brief(app, &r)))).collect() }
fn of_account(app: &App, p: &str, h: &str, stable: Option<&str>) -> Vec<Value> {
    let v: Vec<Row> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM works w WHERE EXISTS(SELECT 1 FROM (SELECT ?1 platform, ?2 handle, ?3 stable_id) b WHERE {}) AND hidden IS NULL ORDER BY coalesce(published_at,added_at) DESC LIMIT 200", bindings::SAME))?; let r = s.query_map(params![p, h, stable], row)?.collect(); r }).unwrap_or_default();
    v.iter().map(|r| brief(app, r)).collect()
}

/// Where an author publishes: their verified accounts, and here.
fn places(app: &App, root: &str) -> Vec<(String, String, Option<String>)> { bindings::of_root(app, root).into_iter().filter(|b| b.state == "ok").map(|b| (b.platform, b.handle, b.stable)).chain([(HERE.to_string(), root.to_string(), Some(root.to_string()))]).collect() }

/// An author's works here, the latest first.
pub fn latest(app: &App, root: &str, n: usize) -> Vec<Value> {
    let mut works: Vec<Value> = places(app, root).iter().flat_map(|(p, h, s)| of_account(app, p, h, s.as_deref())).filter(|w| w["root"] == root).collect();
    works.sort_by_key(|w| std::cmp::Reverse(w["published"].as_i64().or(w["added"].as_i64())));
    works.truncate(n);
    works
}

#[derive(Deserialize)]
pub struct Older { before: Option<String> }
/// What the authors and projects this account has subscribed to have put up, the latest first,
/// every one of them.
pub async fn stream(State(app): S, Me(a): Me, axum::extract::Query(q): axum::extract::Query<Older>) -> Api<Json<Value>> {
    const PAGE: usize = 30;
    let held = crate::monthly::held(&app, &a);
    let key = |w: &Value| (w["added"].as_i64().unwrap_or(0), w["id"].as_str().unwrap_or("").to_string());
    let (at, id) = match &q.before { Some(b) => { let (t, i) = b.split_once('-').ok_or_else(|| err::form("before"))?; (t.parse().map_err(|_| err::form("before"))?, i.to_string()) } None => (i64::MAX, String::new()) };
    let mut all: HashMap<String, Value> = HashMap::new();
    // An author's own come first: what is theirs is not said again as a project's.
    for (root, _) in held.iter().filter(|x| x.1.is_none()) {
        for (p, h, s) in places(&app, root) {
            let v: Vec<Row> = app.db.run(|c| { let mut q = c.prepare(&format!("SELECT {COLS} FROM works w WHERE EXISTS(SELECT 1 FROM (SELECT ?1 platform, ?2 handle, ?3 stable_id) b WHERE {}) AND hidden IS NULL AND (added_at<?4 OR added_at=?4 AND id<?5) ORDER BY added_at DESC, id DESC LIMIT 31", bindings::SAME))?; let r = q.query_map(params![p, h, s, at, id], row)?.collect(); r })?;
            for r in v { let w = brief(&app, &r); if w["root"] == root.as_str() { all.insert(w["id"].as_str().unwrap_or("").into(), w); } }
        }
    }
    // Who subscribes to a company hears of the works in its projects.
    let of: Vec<String> = held.iter().filter(|x| x.1.is_none()).filter(|x| crate::company::load(&app, &x.0).is_some()).flat_map(|x| crate::projects::of_company(&app, &x.0)).chain(held.iter().filter_map(|x| x.1.clone())).collect();
    for p in &of { for mut w in crate::projects::works_of(&app, p) { let k = key(&w); if k < (at, id.clone()) && !all.contains_key(&k.1) { w["project"] = json!({"id": p, "title": crate::projects::title(&app, p)}); all.insert(k.1, w); } } }
    let mut v: Vec<Value> = all.into_values().collect();
    v.sort_by_key(|w| std::cmp::Reverse(key(w)));
    let more = v.len() > PAGE;
    v.truncate(PAGE);
    let next = v.last().filter(|_| more).map(|w| { let (t, i) = key(w); format!("{t}-{i}") });
    Ok(Json(json!({"works": v, "next": next, "subs": held.len()})))
}

pub async fn show(State(app): S, Maybe(me): Maybe, Path(id): Path<String>) -> Api<Json<Value>> {
    let r = load(&app, &id).ok_or_else(|| err::missing("work"))?;
    if r.hidden.as_deref() == Some("author") { return Err(err::missing("work")) }
    if let Some(rule) = &r.hidden { return Ok(Json(json!({"id": id, "hidden": rule}))) }
    let Some(b) = r.author(&app) else { return Ok(Json(json!({"id": id, "hidden": "unverified"}))) };
    let mut v = brief(&app, &r);
    v["author"] = author_json(&app, &b.root);
    v["binding"] = bindings::public(&b);
    let own = me.as_deref().is_some_and(|m| is_author(&app, m, &id));
    v["mine"] = json!(own);
    v["saved"] = json!(me.as_ref().is_some_and(|m| app.db.run(|c| c.query_row("SELECT 1 FROM saves WHERE account=? AND work=?", [m, &id], |_| Ok(())).optional()).ok().flatten().is_some()));
    v["liked"] = json!(me.as_ref().is_some_and(|m| crate::notes::liked(&app, m, &id)));
    let (likes, saves) = crate::notes::counts(&app, &id);
    v["likes"] = json!(likes);
    v["saves"] = json!(saves);
    v["post"] = crate::posts::of(&app, &id);
    v["note"] = crate::notes::of(&app, &id, &b.root, own);
    v["records"] = crate::grants::records_brief(&app, &id);
    v["grant"] = crate::grants::grant_json(&app, &id);
    let linked = |sql: &str| -> Vec<(String, String, bool, i64)> { app.db.run(|c| { let mut s = c.prepare(sql)?; let r = s.query_map([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect(); r }).unwrap_or_default() };
    let view = |l: Vec<(String, String, bool, i64)>| -> Vec<Value> { l.into_iter().filter_map(|(o, by, au, at)| { let w = brief(&app, &load(&app, &o).filter(|r| here(&app, r))?); Some(json!({"work": w, "by": card(&app, &by), "byAuthor": au, "at": at})) }).collect() };
    v["from"] = json!(view(linked("SELECT other,by_account,by_author,at FROM links WHERE kind='from' AND work=? ORDER BY at")));
    v["outside"] = json!(app.db.run(|c| { let mut s = c.prepare("SELECT url FROM outside WHERE work=? ORDER BY at")?; let r: rusqlite::Result<Vec<String>> = s.query_map([&id], |r| r.get(0))?.collect(); r })?);
    v["same"] = json!(view(linked("SELECT other,by_account,by_author,at FROM links WHERE kind='same' AND work=?1 UNION SELECT work,by_account,by_author,at FROM links WHERE kind='same' AND other=?1")));
    let mut made = view(linked("SELECT work,by_account,by_author,at FROM links WHERE kind='from' AND other=? ORDER BY at DESC LIMIT 100"));
    for m in &mut made { let w = m["work"]["id"].as_str().unwrap_or("").to_string(); // An authorization speaks for the one original it was given for.
        let g = crate::grants::grant_json(&app, &w); if g["origin"] == id.as_str() { m["grant"] = g } }
    v["derived"] = json!(made);
    v["comments"] = json!(app.db.run(|c| c.query_row("SELECT count(*) FROM comments WHERE work=? AND gone IS NULL", [&id], |r| r.get::<_, i64>(0)))?);
    v["supporters"] = json!(crate::support::of_work(&app, &id, &b.root, me.as_deref()));
    v["projects"] = json!(crate::projects::of_work(&app, &id, &b.root));
    Ok(Json(v))
}
pub fn topics(v: &[String]) -> Vec<String> {
    let mut t: Vec<String> = v.iter().map(|x| clean(x.trim_start_matches('#'), 20).to_lowercase()).filter(|x| !x.is_empty()).collect();
    let mut seen = HashSet::new(); t.retain(|x| seen.insert(x.clone())); t.truncate(8);
    t
}
#[derive(Deserialize)]
pub struct Edit { topics: Vec<String> }
pub async fn edit(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Edit>) -> Api<Json<Value>> {
    if !is_author(&app, &a, &id) { return Err(err::forbidden("not the author")) }
    let t = topics(&q.topics);
    app.db.run(|c| c.execute("UPDATE works SET topics=? WHERE id=?", params![json!(t).to_string(), id]))?;
    app.bus.say(format!("work:{id}"), "work", json!({"id": id}));
    Ok(Json(json!({"topics": t})))
}

#[derive(Deserialize)]
pub struct Link { kind: String, other: String }
/// Only the author says what a work came from, and which of their own works elsewhere is the same.
pub async fn link(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Link>) -> Api<Json<Value>> {
    limit(&app, &a, "link", 20)?;
    let root = author_of(&app, &id).filter(|r| identity::root_of(&app, &a).as_deref() == Some(r)).ok_or_else(|| err::forbidden("not the author"))?;
    if !["from", "same"].contains(&q.kind.as_str()) { return Err(err::form("kind")) }
    if title(&app, &id).is_none() { return Err(err::missing("work")) }
    let u = find_link(&q.other).ok_or_else(|| err::coded(400, "E_NOT_LINK"))?;
    // A page of this site stands for the work it shows.
    let inside = q.other.split("/w/").nth(1).map(|x| x.chars().take_while(|c| c.is_ascii_hexdigit()).collect::<String>()).filter(|x| x.len() == 16 && title(&app, x).is_some());
    let other = match (inside, q.kind.as_str()) {
        (Some(x), _) => x,
        (None, "same") => take(&app, &a, &root, &u).await?,
        // An original whose author is not here is named by its address and nothing more.
        _ => {
            let at = match app.resolver.find(&u).await { Ok(Found::Work(w)) => w.url, Ok(_) => return Err(err::coded(422, "E_WORK_LINK")), Err(Miss::Gone) => return Err(err::coded(404, "E_GONE")), Err(_) => { let mut u = u.clone(); u.set_fragment(None); u.to_string() } };
            let o = work_id(&at);
            if title(&app, &o).is_none() { app.db.run(|c| c.execute("INSERT OR IGNORE INTO outside VALUES(?,?,?)", params![id, at, now()]))?; app.bus.say(format!("work:{id}"), "work", json!({"id": id})); return Ok(Json(json!({"outside": at}))) }
            o
        }
    };
    if other == id { return Err(err::form("itself")) }
    if q.kind == "same" && author_of(&app, &other).as_deref() != Some(&root) { return Err(err::coded(403, "E_NOT_YOURS")) }
    // A work cannot come from one that comes from it.
    if q.kind == "from" { let mut at = vec![other.clone()]; let mut seen = HashSet::new(); while let Some(x) = at.pop() { if x == id { return Err(err::coded(409, "E_CIRCLE")) } if seen.insert(x.clone()) && seen.len() < 500 { let n: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT other FROM links WHERE kind='from' AND work=?")?; let r = s.query_map([&x], |r| r.get(0))?.collect(); r })?; at.extend(n) } } }
    app.db.run(|c| c.execute("INSERT OR IGNORE INTO links(kind,work,other,by_account,by_author,at) VALUES(?,?,?,?,1,?)", params![q.kind, id, other, a, now()]))?;
    if q.kind == "from" { if let Some(r) = author_of(&app, &other) { for h in identity::kept(&app, &r).map(|x| x.0.here).unwrap_or_default() { if h != a { accounts::notice(&app, &h, "derived", json!({"from": a, "work": id, "other": other})) } } } }
    for x in [&id, &other] { app.bus.say(format!("work:{x}"), "work", json!({"id": x})) }
    Ok(Json(json!({"other": other})))
}
pub async fn unlink(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Link>) -> Api<Json<Value>> {
    if !is_author(&app, &a, &id) { return Err(err::forbidden("not the author")) }
    let n = app.db.tx(|c| -> rusqlite::Result<usize> {
        if q.other.starts_with("http") { return c.execute("DELETE FROM outside WHERE work=? AND url=?", [&id, &q.other]) }
        let n = c.execute("DELETE FROM links WHERE kind=?1 AND ((work=?2 AND other=?3) OR (kind='same' AND work=?3 AND other=?2))", params![q.kind, id, q.other])?;
        // Without its original an authorization says nothing.
        if n > 0 && q.kind == "from" && c.execute("DELETE FROM grants WHERE work=? AND origin=?", [&id, &q.other])? > 0 { c.execute("DELETE FROM grant_watch WHERE work=?", [&id])?; }
        Ok(n)
    })?;
    if n == 0 { return Err(err::missing("link")) }
    for x in [&id, &q.other] { app.bus.say(format!("work:{x}"), "work", json!({"id": x})) }
    Ok(Json(json!({})))
}

// ---------- the public directory: what the reader's own device recommends from

pub fn tagged(h: &HeaderMap, v: Value) -> Response {
    let b = v.to_string();
    let e = format!("\"{}\"", hex_encode(&sha256(b.as_bytes())[..8]));
    if h.get(header::IF_NONE_MATCH).and_then(|x| x.to_str().ok()) == Some(e.as_str()) { return (StatusCode::NOT_MODIFIED, [(header::ETAG, e)]).into_response() }
    ([(header::CONTENT_TYPE, "application/json".to_string()), (header::ETAG, e), (header::CACHE_CONTROL, "no-cache".into()), (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*".into())], b).into_response()
}
pub async fn directory(State(app): S, h: HeaderMap) -> Api<Response> {
    let v: Vec<Row> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM works WHERE hidden IS NULL AND gone_at IS NULL ORDER BY added_at DESC LIMIT 5000"))?; let r = s.query_map([], row)?.collect(); r })?;
    Ok(tagged(&h, json!({"works": v.iter().filter(|r| here(&app, r)).map(|r| { let mut x = brief(&app, r); if let Some(o) = x.as_object_mut() { for k in ["fetched", "titleBy", "gone"] { o.remove(k); } } x }).collect::<Vec<_>>()})))
}
fn verified_roots(app: &App) -> Vec<String> { app.db.run(|c| { let mut s = c.prepare("SELECT DISTINCT root FROM bindings WHERE state='ok' LIMIT 5000")?; let r: rusqlite::Result<Vec<String>> = s.query_map([], |r| r.get(0))?.collect(); r }).unwrap_or_default().into_iter().filter(|r| bindings::of_root(app, r).iter().any(|b| b.state == "ok")).collect() }
pub async fn authors(State(app): S, h: HeaderMap) -> Api<Response> {
    let v: Vec<Value> = verified_roots(&app).iter().filter_map(|r| {
        let (a, _, _) = identity::kept(&app, r)?;
        if a.moved.is_some() { return None }
        let b = bindings::of_root(&app, r);
        let ok: Vec<&Binding> = b.iter().filter(|x| x.state == "ok").collect();
        let backs: Vec<String> = a.here.iter().flat_map(|x| crate::support::roots_of(&app, x)).collect();
        Some(json!({"root": r, "name": a.name.clone().or_else(|| own_name(&app, &a)).or_else(|| ok.first().and_then(|x| x.display.clone())), "avatar": face(&app, &a, &b), "accounts": ok.iter().map(|x| json!({"platform": x.platform, "handle": x.handle, "display": x.display})).collect::<Vec<_>>(), "backs": backs, "supporters": crate::support::names(&app, r), "also": a.here.iter().map(|x| card(&app, x)).flat_map(|c| [c["handle"].as_str().map(|h| format!("@{h}")), c["name"].as_str().map(str::to_string)]).flatten().collect::<Vec<_>>(), "wears": a.here.iter().find_map(|x| crate::badges::worn(&app, x)), "bio": a.here.first().and_then(|x| bio(&app, x))}))
    }).collect();
    Ok(tagged(&h, json!({"authors": v})))
}
/// The name the author's account has here.
fn own_name(app: &App, a: &identity::Author) -> Option<String> { a.here.iter().find_map(|h| card(app, h)["name"].as_str().map(str::to_string)) }
pub fn bio(app: &App, a: &str) -> Option<String> { app.db.run(|c| c.query_row("SELECT bio FROM accounts WHERE address=?", [a], |r| r.get::<_, String>(0)).optional()).ok().flatten().filter(|b| !b.is_empty()) }
fn face(app: &App, a: &identity::Author, b: &[Binding]) -> Option<String> {
    a.here.iter().find_map(|h| app.db.run(|c| c.query_row("SELECT avatar FROM accounts WHERE address=? AND avatar IS NOT NULL", [h], |r| r.get::<_, String>(0)).optional()).ok().flatten()).map(|s| format!("/avatars/{s}.jpg")).or_else(|| b.iter().filter(|x| x.state == "ok").find_map(|x| x.avatar.clone()))
}

/// Name, picture and verified accounts, for a list.
/// An author, or a company, as a list shows it.
pub fn face_of(app: &App, root: &str) -> Value { if let Some(c) = crate::company::face(app, root) { return c } let v = author_json(app, root); json!({"root": root, "name": v["name"], "avatar": v["avatar"], "verified": v["verified"], "at": v["at"]}) }
pub fn author_json(app: &App, root: &str) -> Value {
    let Some((a, at, e)) = identity::kept(app, root) else { return Value::Null };
    let b = bindings::of_root(app, root);
    let accounts: Vec<Value> = b.iter().map(|x| { let mut v = bindings::public(x); if let Some(s) = a.accounts.iter().find(|s| s.platform == x.platform && s.handle == x.handle) { v["since"] = json!(s.since); v["written"] = json!(s.written); } v }).collect();
    let here: Vec<Value> = a.here.iter().map(|x| card(app, x)).filter(|c| c.get("handle").is_some()).collect();
    json!({"root": root, "name": a.name.clone().or_else(|| own_name(app, &a)).or_else(|| b.iter().find(|x| x.state == "ok").and_then(|x| x.display.clone())), "named": a.name.is_some(), "since": a.since, "payout": a.payout, "accounts": accounts, "verified": b.iter().any(|x| x.state == "ok"), "here": here, "avatar": face(app, &a, &b),
        "bio": a.here.first().and_then(|x| bio(app, x)), "wears": a.here.iter().find_map(|x| crate::badges::worn(app, x)), "moved": a.moved, "readAt": at, "error": e.is_some(), "enough": crate::support::is_enough(app, root), "shop": crate::shop::is_open(app, root), "price": crate::monthly::price(app, root), "at": crate::company::beside(app, root)})
}
pub async fn author(State(app): S, Maybe(me): Maybe, Path(root): Path<String>) -> Api<Json<Value>> {
    let root = root.to_lowercase();
    if !identity::is_root(&root) { return Err(err::form("root")) }
    let a = identity::at_most(&app, &root, 60).await.map_err(|e| err::unread(e.to_string()))?;
    if a.since.is_none() { return Err(err::missing("identity")) }
    // An author is somebody with a verified account; until then the page is for its owner only.
    let own = me.as_ref().is_some_and(|m| a.here.contains(m));
    if !own && a.moved.is_none() && !bindings::joined(&app, &root) { return Err(err::missing("author")) }
    { let (x, y) = (app.clone(), root.clone()); tokio::spawn(async move { bindings::check_all(&x, &y, false).await }); }
    let mut v = author_json(&app, &root);
    v["works"] = json!(latest(&app, &root, usize::MAX));
    v["supporters"] = json!(crate::backers::of_root(&app, &root, me.as_deref()));
    v["projects"] = json!(crate::projects::of_root(&app, &root, own));
    v["badges"] = json!(crate::badges::of_root(&app, &root));
    v["backs"] = json!(a.here.iter().flat_map(|x| crate::backers::by_account(&app, x, false)).collect::<Vec<_>>());
    v["rooms"] = json!(crate::chat::rooms_of(&app, &root));
    v["mine"] = json!(own);
    if own && crate::shop::kept_by(&app, &root) { v["shop"] = json!(true) }
    if own { v["money"] = crate::projects::money_of(&app, &root)? }
    v["shelved"] = json!(me.as_ref().is_some_and(|m| accounts::shelved(&app, m, &root)));
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct Check { url: Option<String> }
/// Reads the platform pages again now, or a page just pointed at (X needs a post).
pub async fn check(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Path(root): Path<String>, Json(q): Json<Check>) -> Api<Json<Value>> {
    limit(&app, &ip, "check", 12)?;
    let root = root.to_lowercase();
    if !identity::is_root(&root) { return Err(err::form("root")) }
    identity::refresh(&app, &root).await.map_err(|e| err::unread(e.to_string()))?;
    let mut said = Value::Null;
    if let Some(u) = q.url.filter(|u| !u.trim().is_empty()) {
        let u = find_link(&u).ok_or_else(|| err::coded(400, "E_NOT_LINK"))?;
        let t = resolve::target(&u).ok_or_else(|| err::coded(400, "E_NOT_LINK"))?;
        if matches!(t, resolve::Target::XProfile(_)) { return Err(err::coded(422, "E_X_POST")) }
        let t = match t { resolve::Target::YoutubeVideo(_) | resolve::Target::BiliVideo(_) | resolve::Target::GithubRepo(..) => return Err(err::coded(422, "E_PROFILE")), t => t };
        let p = match app.resolver.profile_of(&t).await { Ok(p) => p, Err(Miss::Gone) => return Err(err::coded(404, "E_NO_PAGE")), Err(_) => return Err(err::unread("page")) };
        let (named, any) = (resolve::points_at(&p.text, &root), resolve::points(&p.text));
        let (pf, h) = (p.platform, p.handle.clone());
        let o = bindings::from_page(&app, p, &root).await.map_err(|e| err::unread(e.to_string()))?;
        said = json!({"platform": pf, "handle": h, "marker": named, "other": any && !named, "onChain": o.said_on_chain && o.root.as_deref() == Some(&root)});
    } else { bindings::check_all(&app, &root, true).await }
    Ok(Json(json!({"author": author_json(&app, &root), "said": said})))
}

/// Works are looked at again every few days: deleted ones are marked, renamed titles follow.
pub async fn recheck(app: Arc<App>) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        let t = now();
        let w: Vec<(String, String)> = app.db.run(|c| { let mut s = c.prepare("SELECT id,url FROM works WHERE source NOT IN ('reader','here') AND fetched_at<? ORDER BY fetched_at LIMIT 5")?; let r = s.query_map([t - 3 * 86400], |r| Ok((r.get(0)?, r.get(1)?)))?.collect(); r }).unwrap_or_default();
        for (id, u) in w {
            if find_link(&u).is_none() { continue }
            match reread(&app, &id).await {
                Ok(()) => app.bus.say(format!("work:{id}"), "work", json!({"id": id})),
                Err(Miss::Gone) => { app.bus.say(format!("work:{id}"), "work", json!({"id": id})); }
                _ => { let _ = app.db.run(|c| c.execute("UPDATE works SET fetched_at=? WHERE id=?", params![t - 2 * 86400, id])); }
            }
        }
    }
}

/// What a link says of itself where it is posted: a title, a line, and a picture when the page has
/// one of its own.
pub struct Preview { pub title: String, pub about: String, pub image: Option<String> }
pub fn preview(app: &App, path: &str, zh: bool) -> Preview {
    let line = if zh { "订阅和支持自己喜欢的创作者，在这里与他们建立连接" } else { "Subscribe to and support the creators you love, and connect with them here" };
    let say = |title: String, about: Option<String>, image: Option<String>| Preview { title: format!("{title} · nedavah"), about: about.filter(|a| !a.is_empty()).unwrap_or_else(|| line.into()), image };
    let pic = |v: &Value| v.as_str().filter(|s| s.starts_with("https://") || s.starts_with('/')).map(|s| if s.starts_with('/') { format!("{}{s}", app.cfg.origin) } else { s.to_string() });
    // A work and a project: their own card; when its title is in a script the card cannot write, the cover.
    let of = |k: &str| crate::card::address(app, &format!("{k}-{}-{}", path[2..].split('/').next().unwrap_or(""), if zh { "zh" } else { "en" }));
    if let Some(r) = path.strip_prefix("w/").and_then(|i| load(app, i)).filter(|r| here(app, r)) {
        let b = brief(app, &r);
        return say(b["title"].as_str().unwrap_or("").into(), Some([b["authorName"].as_str(), b["line"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(" · ")), of("w").or_else(|| pic(&b["thumb"])).or_else(|| pic(&b["picture"])));
    }
    if let Some(n) = path.strip_prefix("c/").and_then(|a| crate::company::title(app, &a.to_lowercase())) { return say(n, None, None) }
    if let Some(p) = path.strip_prefix("p/").and_then(|i| crate::projects::load(app, i)).filter(|p| crate::projects::title(app, &p.id).is_some()) {
        let cover = crate::projects::brief_of(app, &p.id).and_then(|b| pic(&b["cover"]));
        return say(p.title.clone(), identity::kept(app, &p.root).and_then(|a| a.0.name), of("p").or(cover));
    }
    // Somebody's page, whichever part of it: their own card.
    if let Some((r, (a, _, _))) = path.strip_prefix("a/").and_then(|p| p.split('/').next()).filter(|r| bindings::joined(app, r)).and_then(|r| Some((r, identity::kept(app, r)?))) { if let Some(n) = author_json(app, r)["name"].as_str().map(str::to_string).or(a.name) { return say(n, None, crate::card::address(app, &format!("a-{r}"))) } }
    if let Some(h) = path.strip_prefix('@') {
        if let Some(a) = accounts::find(app, h) {
            let c = card(app, &a);
            let id = identity::root_of(app, &a).filter(|r| bindings::joined(app, r)).map_or_else(|| format!("u-{a}"), |r| format!("a-{r}"));
            return say(format!("{} (@{h})", c["name"].as_str().unwrap_or("")), None, crate::card::address(app, &id));
        }
    }
    Preview { title: "nedavah".into(), about: line.into(), image: None }
}
