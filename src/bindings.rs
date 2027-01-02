//! Holding a platform account against an identity: the identity names the account on chain,
//! and the account's public page names the identity. Only when both are read is it verified.
use crate::db::now;
use crate::identity::{self, Author};
use crate::resolve::{markers, points, points_at, Miss, Profile};
use crate::App;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::sync::Arc;

/// `ok` both halves read. `gone` the page was read and the marker is not there. `other` the page
/// names another identity. `older` another identity named the same account later, and its half
/// is verified too. `moved` the account is no longer the one that was verified. `waiting`
/// never read, or no page to read yet.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Binding {
    pub root: String,
    pub platform: String,
    pub handle: String,
    pub state: String,
    pub display: Option<String>,
    pub avatar: Option<String>,
    pub evidence: Option<String>,
    pub checked: Option<i64>,
    /// The last reading failed at this time; what is shown is from `checked`.
    pub unread: Option<i64>,
    #[serde(skip)]
    pub stable: Option<String>,
}

const COLS: &str = "root,platform,handle,state,display,avatar,evidence,checked_at,unread_at,stable_id";
fn row(r: &rusqlite::Row) -> rusqlite::Result<Binding> {
    Ok(Binding { root: r.get(0)?, platform: r.get(1)?, handle: r.get(2)?, state: r.get(3)?, display: r.get(4)?, avatar: r.get(5)?, evidence: r.get(6)?, checked: r.get(7)?, unread: r.get(8)?, stable: r.get(9)? })
}
pub fn of_root(app: &App, root: &str) -> Vec<Binding> {
    let mut v: Vec<Binding> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM bindings WHERE root=? ORDER BY state<>'ok', platform, handle"))?; let v = s.query_map([root], row)?.collect(); v }).unwrap_or_default();
    for b in v.iter_mut().filter(|b| b.state == "ok") { if verified(app, &b.platform, Some(&b.handle), b.stable.as_deref()).is_some_and(|x| x.root != b.root) { b.state = "older".into() } }
    v
}
/// A work and a binding are of one account when the platform's own number for the account is the
/// same; names can be given up and taken by somebody else. Only where the platform gives no
/// number does the name decide. `w` is a row with `handle` and `stable_id`, `b` one of bindings.
pub const SAME: &str = "b.platform=w.platform AND CASE WHEN w.stable_id IS NOT NULL AND b.stable_id IS NOT NULL THEN b.stable_id=w.stable_id ELSE b.handle=w.handle END";
/// The verified identity behind a platform account. Two identities may both be verified, for
/// instance when an old post still names the old one: the one that named the account later on
/// chain stands, however often either is read.
pub fn verified(app: &App, platform: &str, handle: Option<&str>, stable: Option<&str>) -> Option<Binding> {
    let cols = COLS.split(',').map(|c| format!("b.{c}")).collect::<Vec<_>>().join(",");
    app.db.run(|c| c.query_row(&format!("SELECT {cols} FROM bindings b JOIN (SELECT ?1 platform, ?2 handle, ?3 stable_id) w ON {SAME} WHERE b.state='ok' ORDER BY b.said_at DESC, b.root LIMIT 1"), params![platform, handle, stable], row).optional()).ok().flatten()
}
/// Whether an identity has a verified account: only then is its author on this site.
pub fn joined(app: &App, root: &str) -> bool { of_root(app, root).iter().any(|b| b.state == "ok") }
pub fn one(app: &App, root: &str, platform: &str, handle: &str) -> Option<Binding> {
    app.db.run(|c| c.query_row(&format!("SELECT {COLS} FROM bindings WHERE root=? AND platform=? AND handle=?"), [root, platform, handle], row).optional()).ok().flatten()
}

/// Compares a page just read with an identity's table and keeps the outcome.
fn judge(app: &App, a: &Author, p: &Profile) -> Option<Binding> {
    let names: Vec<&str> = std::iter::once(p.handle.as_str()).chain(p.also.iter().map(String::as_str)).collect();
    let said = a.accounts.iter().find(|x| x.platform == p.platform && names.contains(&x.handle.as_str()))?;
    let old = one(app, &a.root, p.platform, &said.handle);
    let same = match (old.as_ref().and_then(|o| o.stable.as_ref()), &p.stable_id) { (Some(x), Some(y)) => x == y, _ => true };
    let state = if !same { "moved" } else if points_at(&p.text, &a.root) { "ok" } else if !points(&p.text) { "gone" } else { "other" };
    let t = now();
    let r = app.db.run(|c| c.execute("INSERT INTO bindings(root,platform,handle,state,stable_id,display,avatar,evidence,checked_at,ok_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,CASE WHEN ?4='ok' THEN ?9 END)
        ON CONFLICT(root,platform,handle) DO UPDATE SET state=?4, stable_id=CASE WHEN ?4='ok' THEN ?5 ELSE stable_id END, display=?6, avatar=?7, evidence=?8, checked_at=?9, unread_at=NULL, ok_at=CASE WHEN ?4='ok' THEN ?9 ELSE ok_at END",
        params![a.root, p.platform, said.handle, state, p.stable_id, p.display, p.avatar, p.page, t]));
    if let Err(e) = r { tracing::error!("bindings: {e}") }
    let was = old.map(|o| o.state).unwrap_or_default();
    if was != state {
        app.bus.say(format!("author:{}", a.root), "author", json!({"root": a.root}));
        tell_works(app, &a.root);
        if was == "ok" { for h in &a.here { crate::accounts::notice(app, h, "binding-lost", json!({"platform": p.platform, "handle": said.handle, "state": state, "left": of_root(app, &a.root).iter().filter(|b| b.state == "ok").count()})) } }
    }
    one(app, &a.root, p.platform, &said.handle)
}

/// Every page that shows this author's works hears that something about the author changed.
pub fn tell_works(app: &App, root: &str) {
    let ids: Vec<String> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT w.id FROM works w JOIN bindings b ON {SAME} WHERE b.root=?1 UNION SELECT id FROM works WHERE platform='nedavah' AND handle=?1 LIMIT 500"))?; let v = s.query_map([root], |r| r.get(0))?.collect(); v }).unwrap_or_default();
    for id in ids { app.bus.say(format!("work:{id}"), "work", json!({"id": id})) }
}

pub struct Outcome { pub root: Option<String>, pub binding: Option<Binding>, pub profile: Profile, pub said_on_chain: bool }

/// Someone points at a page: find the marker on it, read that identity, compare.
pub async fn from_page(app: &Arc<App>, p: Profile, root: &str) -> anyhow::Result<Outcome> {
    let mut found = markers(&p.text);
    if points_at(&p.text, root) && !found.iter().any(|r| r == root) { found.insert(0, root.to_string()) }
    let mut out = Outcome { root: found.first().cloned(), binding: None, said_on_chain: false, profile: p };
    for r in found.iter().take(3) {
        let a = identity::at_most(app, r, 10).await?;
        if let Some(b) = judge(app, &a, &out.profile) { out.root = Some(r.clone()); out.said_on_chain = true; out.binding = Some(b); break }
    }
    Ok(out)
}

/// Reads one account's page again. A page that cannot be read changes nothing but the note
/// that it could not be read.
pub async fn check(app: &Arc<App>, a: &Author, b: &Binding) -> Option<Binding> {
    match app.resolver.profile(&b.platform, &b.handle, b.evidence.as_deref()).await {
        Ok(p) => {
            // The page answered under another name: the account moved on.
            if let Some(n) = judge(app, a, &p) { return Some(n) }
            let _ = app.db.run(|c| c.execute("UPDATE bindings SET state='moved', checked_at=?, unread_at=NULL WHERE root=? AND platform=? AND handle=?", params![now(), a.root, b.platform, b.handle]));
            if b.state == "ok" { lost(app, a, b, "moved") }
        }
        // Gone once may be a hiccup; gone again after a while is gone.
        Err(Miss::Gone) if b.unread.is_some_and(|t| now() - t > 300) => {
            let _ = app.db.run(|c| c.execute("UPDATE bindings SET state='gone', checked_at=?, unread_at=NULL WHERE root=? AND platform=? AND handle=?", params![now(), a.root, b.platform, b.handle]));
            if b.state == "ok" { lost(app, a, b, "gone") }
        }
        Err(_) => { let _ = app.db.run(|c| c.execute("UPDATE bindings SET unread_at=coalesce(unread_at,?) WHERE root=? AND platform=? AND handle=?", params![now(), a.root, b.platform, b.handle])); }
    }
    one(app, &a.root, &b.platform, &b.handle)
}
/// A verified account that is none any more: every page of the author hears, and the author with the reason.
fn lost(app: &App, a: &Author, b: &Binding, state: &str) {
    app.bus.say(format!("author:{}", a.root), "author", json!({"root": a.root}));
    tell_works(app, &a.root);
    let left = of_root(app, &a.root).iter().filter(|x| x.state == "ok").count();
    for h in &a.here { crate::accounts::notice(app, h, "binding-lost", json!({"platform": b.platform, "handle": b.handle, "state": state, "left": left})) }
}
pub async fn check_all(app: &Arc<App>, root: &str, force: bool) {
    let Some((a, _, _)) = identity::kept(app, root) else { return };
    for b in of_root(app, root) {
        if b.platform == "x" && b.evidence.is_none() { continue }
        if force || b.state == "waiting" { check(app, &a, &b).await; }
    }
}

/// Every verified page is read again once a day; one that failed, every quarter of an hour.
pub async fn daily(app: Arc<App>) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        let t = now();
        let due: Vec<Binding> = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM bindings WHERE (evidence IS NOT NULL OR platform<>'x') AND ((unread_at IS NULL AND coalesce(checked_at,0)<?) OR (unread_at IS NOT NULL AND unread_at<? AND coalesce(checked_at,0)<?)) LIMIT 20"))?; let v = s.query_map([t - 86400, t - 900, t - 900], row)?.collect(); v }).unwrap_or_default();
        for b in due { if let Some((a, _, _)) = identity::kept(&app, &b.root) { check(&app, &a, &b).await; } }
    }
}

pub fn public(b: &Binding) -> Value { json!({"platform": b.platform, "handle": b.handle, "state": b.state, "display": b.display, "avatar": b.avatar, "evidence": b.evidence, "checked": b.checked, "unread": b.unread}) }
