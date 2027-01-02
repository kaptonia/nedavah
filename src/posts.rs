//! What an author publishes here: an article, a set of pictures, a page for something kept
//! elsewhere. It is a work like any other. Its author is the identity that wrote it, so no platform
//! has to be asked; videos and large files stay where they are and are pointed to.
use crate::db::now;
use crate::error::{self as err, Api};
use crate::resolve::{self, clean, find_link, Found, Miss, Target};
use crate::web::{limit, Me, S};
use crate::{bindings, identity, notes, pictures, works, App};
use akhuzan_market::crypto::{hex_encode, random};
use axum::extract::{Path, State};
use axum::Json;
use futures_util::stream::{self, StreamExt};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::sync::Arc;
use std::time::Duration;
use url::Url;

/// How this site is named where a work says where it was published.
pub const HERE: &str = "nedavah";
const CARDS: usize = 10;
const LINKS: usize = 10;

#[derive(Deserialize)]
pub struct Write { title: String, #[serde(default)] body: String, #[serde(default)] links: Vec<String>, #[serde(default)] cover: Option<String>, #[serde(default)] topics: Option<Vec<String>> }

fn author(app: &App, me: &str) -> Api<String> { identity::root_of(app, me).filter(|r| bindings::joined(app, r)).ok_or_else(|| err::coded(403, "E_NOT_AUTHOR")) }

/// What a platform says of a work of its own; nothing for a place that says nothing of authors.
async fn card(app: &Arc<App>, u: &Url) -> Api<Option<Value>> {
    if matches!(resolve::target(u), None | Some(Target::Web(_))) { return Ok(None) }
    match app.resolver.find(u).await {
        Ok(Found::Work(w)) => Ok(Some(json!({"url": w.url, "platform": w.platform, "kind": w.kind, "title": w.title, "author": w.author_name, "handle": w.handle, "stable": w.stable_id, "thumb": w.thumb}))),
        Ok(Found::Profile(_)) => Ok(None),
        Err(Miss::NotALink) => Err(err::coded(400, "E_NOT_LINK")),
        Err(Miss::Gone) => Err(err::coded(404, "E_GONE")),
        Err(Miss::Unread(_)) => Err(err::unread("platform")),
    }
}
fn whose(app: &App, c: &Value) -> Option<String> { bindings::verified(app, c["platform"].as_str()?, c["handle"].as_str(), c["stable"].as_str()).map(|b| b.root) }
/// An address a post stands for. On a platform that says who published a thing it has to be the
/// author's own; of any other place the page says that nobody has checked.
async fn link(app: &Arc<App>, root: &str, text: &str) -> Api<(String, Option<Value>)> {
    let bad = || err::coded(400, "E_NOT_LINK");
    let mut u = find_link(text).ok_or_else(bad)?;
    let own = Url::parse(&app.cfg.origin).ok().and_then(|o| o.host_str().map(str::to_string));
    if u.host_str().map(str::to_string) == own { return Err(err::coded(400, "E_OWN")) }
    if !u.username().is_empty() || u.password().is_some() || !u.host_str().is_some_and(|h| h.contains('.')) || u.as_str().len() > 1000 { return Err(bad()) }
    let short = u.clone();
    // Behind a short address may stand a platform's.
    if matches!(resolve::target(&u), Some(Target::Web(_))) {
        if let Ok(Some(to)) = tokio::time::timeout(Duration::from_secs(8), app.resolver.lands(&u)).await { if resolve::on_platform(&to) { u = to } }
    }
    match card(app, &u).await? {
        Some(c) => if whose(app, &c).as_deref() == Some(root) { Ok((c["url"].as_str().unwrap_or(u.as_str()).to_string(), Some(c))) } else { Err(err::coded(403, "E_NOT_YOURS")) },
        None if resolve::on_platform(&u) => Err(err::coded(422, "E_PLATFORM_LINK")),
        None => Ok((short.to_string(), None)),
    }
}
/// Addresses standing alone on a line, outside of code.
fn alone(body: &str) -> Vec<String> {
    let (mut v, mut code) = (vec![], false);
    for l in body.lines() {
        let t = l.trim();
        if t.starts_with("```") { code = !code; continue }
        if !code && t.starts_with("https://") && !t.contains(char::is_whitespace) && !v.iter().any(|x| x == t) { v.push(t.to_string()) }
    }
    v
}
fn kind(link: bool, first: Option<&Value>, pics: usize, body: &str) -> String {
    let said = body.lines().filter(|l| { let l = l.trim(); !l.starts_with("https://") && !l.contains("](pic:") }).map(|l| l.chars().count()).sum::<usize>();
    let of = |c: &Value| c["kind"].as_str().unwrap_or("link").to_string();
    match (link, first) {
        (true, Some(c)) => of(c),
        (true, None) => "link".into(),
        // A line or two beside a video present it; more than that is an article with a video in it.
        (false, Some(c)) if said < 120 && pics == 0 => of(c),
        // A set of pictures has no more to say than a line or two to each.
        _ if said < 50 * pics => "pictures".into(),
        _ => "article".into(),
    }
}

struct Ready { title: String, body: String, pics: Vec<Value>, links: Vec<String>, cover: Option<String>, cards: Value, kind: String, thumb: Option<String> }
async fn ready(app: &Arc<App>, root: &str, q: &Write, old: &Value) -> Api<Ready> {
    let title = clean(&q.title, 140);
    if title.is_empty() { return Err(err::coded(422, "E_NO_TITLE")) }
    let (body, pics) = notes::settle(app, &q.body)?;
    let given: Vec<String> = q.links.iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    if given.len() > LINKS { return Err(err::coded(422, "E_LINKS")) }
    if body.trim().is_empty() && given.is_empty() { return Err(err::coded(422, "E_EMPTY")) }
    let cover = q.cover.clone().filter(|c| !c.is_empty());
    if cover.as_ref().is_some_and(|c| !pictures::is(app, c)) { return Err(err::coded(422, "E_PICTURE_GONE")) }
    let read: Vec<Api<(String, Option<Value>)>> = stream::iter(given).map(|l| async move { link(app, root, &l).await }).buffered(4).collect().await;
    let (mut links, mut cards, mut main) = (vec![], Map::new(), None);
    for (i, x) in read.into_iter().enumerate() {
        let (l, c) = x?;
        if links.contains(&l) { continue }
        if i == 0 { main = c.clone() }
        if let Some(c) = c { cards.insert(l.clone(), c); }
        links.push(l);
    }
    let at: Vec<String> = alone(&body).into_iter().filter(|l| Url::parse(l).is_ok_and(|u| !matches!(resolve::target(&u), None | Some(Target::Web(_))))).take(CARDS).collect();
    // One that cannot be read now keeps what was read of it before, or stays a plain address.
    let read: Vec<(String, Option<Value>)> = stream::iter(at).map(|l| async move { let c = match Url::parse(&l) { Ok(u) => tokio::time::timeout(Duration::from_secs(10), card(app, &u)).await.ok().and_then(|c| c.ok()).flatten(), Err(_) => None }; (l, c) }).buffered(4).collect().await;
    let mut first = main;
    for (l, c) in read { if let Some(c) = c.or_else(|| old.get(&l).cloned()) { if first.is_none() { first = Some(c.clone()) } cards.insert(l, c); } }
    let kind = kind(!links.is_empty(), first.as_ref(), pics.len(), &body);
    let thumb = cover.as_ref().map(|c| format!("/avatars/{c}.jpg")).or_else(|| if pics.is_empty() { first.and_then(|c| c["thumb"].as_str().map(str::to_string)) } else { None });
    Ok(Ready { title, body, pics, links, cover, cards: Value::Object(cards), kind, thumb })
}
fn keep(app: &App, id: &str, root: &str, r: &Ready) -> Api<()> {
    if r.body.trim().is_empty() { app.db.run(|c| c.execute("DELETE FROM notes WHERE work=? AND hidden IS NULL", [id]))?; } else { notes::put(app, id, root, &r.body, &r.pics)?; }
    app.db.run(|c| c.execute("INSERT INTO posts(work,links,cover,cards) VALUES(?1,?2,?3,?4) ON CONFLICT(work) DO UPDATE SET links=?2, cover=?3, cards=?4", params![id, json!(r.links).to_string(), r.cover, r.cards.to_string()]))?;
    Ok(())
}
pub async fn make(State(app): S, Me(a): Me, Json(q): Json<Write>) -> Api<Json<Value>> {
    limit(&app, &a, "post", 20)?;
    let root = author(&app, &a)?;
    let r = ready(&app, &root, &q, &Value::Null).await?;
    let id = hex_encode(&random::<8>()?);
    let t = now();
    app.db.run(|c| c.execute("INSERT INTO works(id,url,platform,kind,handle,stable_id,title,title_by,published_at,precision,thumb,repost,source,topics,added_by,added_at,fetched_at) VALUES(?1,?2,?3,?4,?5,?5,?6,'author',?7,'second',?8,0,'here',?9,?10,?7,?7)",
        params![id, format!("{}/w/{id}", app.cfg.origin), HERE, r.kind, root, r.title, t, r.thumb, json!(works::topics(q.topics.as_deref().unwrap_or(&[]))).to_string(), a]))?;
    keep(&app, &id, &root, &r)?;
    app.bus.say(format!("author:{root}"), "author", json!({"root": root}));
    app.bus.say(format!("work:{id}"), "work", json!({"id": id}));
    Ok(Json(json!({"work": id})))
}
pub async fn edit(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Write>) -> Api<Json<Value>> {
    limit(&app, &a, "post", 20)?;
    if !is(&app, &id) || works::title(&app, &id).is_none() { return Err(err::missing("post")) }
    let root = works::author_of(&app, &id).filter(|r| identity::root_of(&app, &a).as_deref() == Some(r)).ok_or_else(|| err::forbidden("not the author"))?;
    let r = ready(&app, &root, &q, &load(&app, &id).2).await?;
    app.db.run(|c| c.execute("UPDATE works SET title=?, kind=?, thumb=? WHERE id=?", params![r.title, r.kind, r.thumb, id]))?;
    if let Some(t) = &q.topics { app.db.run(|c| c.execute("UPDATE works SET topics=? WHERE id=?", params![json!(works::topics(t)).to_string(), id]))?; }
    keep(&app, &id, &root, &r)?;
    app.bus.say(format!("work:{id}"), "work", json!({"id": id}));
    Ok(Json(json!({"work": id})))
}
#[derive(Deserialize)]
pub struct Look { url: String, #[serde(default)] main: bool }
/// For the author while writing: what an address will show. Nothing is kept.
pub async fn look(State(app): S, Me(a): Me, Json(q): Json<Look>) -> Api<Json<Value>> {
    limit(&app, &a, "whose", 40)?;
    let root = author(&app, &a)?;
    if q.main { let (l, c) = link(&app, &root, &q.url).await?; return Ok(Json(json!({"link": l, "host": host(&l), "card": c.map(|c| shown(&app, &c))}))) }
    let u = find_link(&q.url).ok_or_else(|| err::coded(400, "E_NOT_LINK"))?;
    Ok(Json(json!({"card": card(&app, &u).await?.map(|c| shown(&app, &c))})))
}

pub fn is(app: &App, id: &str) -> bool { app.db.run(|c| c.query_row("SELECT 1 FROM posts WHERE work=?", [id], |_| Ok(())).optional()).ok().flatten().is_some() }
fn host(l: &str) -> Option<String> { Url::parse(l).ok()?.host_str().map(|h| h.trim_start_matches("www.").to_string()) }
fn shown(app: &App, c: &Value) -> Value { json!({"url": c["url"], "platform": c["platform"], "kind": c["kind"], "title": c["title"], "author": c["author"], "thumb": c["thumb"], "root": whose(app, c)}) }
fn load(app: &App, id: &str) -> (Vec<String>, Option<String>, Value) {
    app.db.run(|c| c.query_row("SELECT links,cover,cards FROM posts WHERE work=?", [id], |r| Ok((serde_json::from_str(&r.get::<_, String>(0)?).unwrap_or_default(), r.get(1)?, serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default()))).optional()).ok().flatten().unwrap_or_default()
}
/// What the work's page shows beside the text.
pub fn of(app: &App, id: &str) -> Value {
    if !is(app, id) { return Value::Null }
    let (links, cover, cards) = load(app, id);
    json!({"links": links, "cover": cover, "cards": cards.as_object().map(|m| m.iter().map(|(k, c)| (k.clone(), shown(app, c))).collect::<Map<_, _>>())})
}
/// Taken off by its author, a post is gone: this is the only place it was.
pub fn erase(app: &App, id: &str) -> rusqlite::Result<()> {
    app.db.tx(|c| { c.execute("DELETE FROM posts WHERE work=?", [id])?; c.execute("DELETE FROM notes WHERE work=? AND hidden IS NULL", [id])?; c.execute("UPDATE works SET title='', thumb=NULL, topics='[]' WHERE id=?", [id])?; Ok(()) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_alone_on_a_line() {
        assert_eq!(alone("看这里\nhttps://youtu.be/abc\n 前 https://x.com/a\n```\nhttps://youtu.be/no\n```\nhttps://youtu.be/abc"), ["https://youtu.be/abc"]);
    }
    #[test]
    fn kinds_follow_what_is_in_it() {
        let v = json!({"kind": "video"});
        assert_eq!(kind(true, None, 3, ""), "link");
        assert_eq!(kind(true, Some(&v), 0, ""), "video");
        assert_eq!(kind(false, Some(&v), 0, "https://youtu.be/abc"), "video");
        assert_eq!(kind(false, None, 1, &"字".repeat(60)), "article");
        assert_eq!(kind(false, None, 2, "两张图\n![长长的图注](pic:0123456789abcdef)"), "pictures");
        assert_eq!(kind(false, Some(&v), 2, &"字".repeat(400)), "article");
        assert_eq!(kind(false, None, 0, "短文"), "article");
    }
}
