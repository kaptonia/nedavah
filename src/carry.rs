//! An identity handed back to the page that asked for it. On an iPhone the site opened from the
//! home screen keeps its storage apart from the browser's, and Zikaron's web client comes back to
//! the browser. So the app opens a wait under the mark of its link, and the page in the browser
//! hands the identity's address over.
//!
//! Anybody signed in can open a wait and send the link to somebody else. All that is ever carried is
//! an address, which is public, and nothing is linked by it: that takes the account's signature and
//! the identity's own entry on the chain. Still the page says whose account waits, and hands over
//! only when a person presses the key. In memory, once, for an hour.

use crate::db::now;
use crate::error::{self as err, Api};
use crate::web::{limit, Me, Visitor, S};
use axum::extract::{Extension, Path, State};
use axum::Json;
use rusqlite::params;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

struct Wait { account: String, until: i64, root: Option<String> }
static WAITS: LazyLock<Mutex<HashMap<String, Wait>>> = LazyLock::new(Default::default);
fn waits() -> std::sync::MutexGuard<'static, HashMap<String, Wait>> { let mut m = WAITS.lock().unwrap_or_else(|e| e.into_inner()); let t = now(); m.retain(|_, w| w.until > t); m }
fn hex(s: &str, n: usize) -> bool { s.len() == n && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) }
fn nobody() -> err::ApiError { err::missing("nobody waits for this") }

#[derive(Deserialize)]
pub struct Open { mark: String }
/// One wait for each account: a new one takes the place of the last.
pub async fn open(State(app): S, Me(a): Me, Json(q): Json<Open>) -> Api<Json<Value>> {
    limit(&app, &a, "carry", 30)?;
    if !hex(&q.mark, 24) { return Err(err::coded(400, "E_FORM")) }
    let mut m = waits(); if m.contains_key(&q.mark) { return Err(err::coded(409, "E_FORM")) }
    m.retain(|_, w| w.account != a); m.insert(q.mark, Wait { account: a, until: now() + 3600, root: None });
    Ok(Json(json!({})))
}
/// The one who waits asks; what was left is given once.
pub async fn take(State(app): S, Me(a): Me, Path(mark): Path<String>) -> Api<Json<Value>> {
    limit(&app, &a, "carried", 1500)?;
    let mut m = waits(); let w = m.get(&mark).filter(|w| w.account == a).ok_or_else(nobody)?;
    let root = w.root.clone(); if root.is_some() { m.remove(&mark); }
    Ok(Json(json!({"identity": root})))
}
pub async fn who(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Path(mark): Path<String>) -> Api<Json<Value>> {
    limit(&app, &ip, "carry", 60)?;
    let a = waits().get(&mark).filter(|w| w.root.is_none()).map(|w| w.account.clone()).ok_or_else(nobody)?;
    let (handle, name): (Option<String>, Option<String>) = app.db.run(|c| c.query_row("SELECT handle, name FROM accounts WHERE address=?", params![a], |r| Ok((r.get(0)?, r.get(1)?))))?;
    Ok(Json(json!({"handle": handle, "name": name, "address": a})))
}
#[derive(Deserialize)]
pub struct Leave { identity: String }
pub async fn leave(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Path(mark): Path<String>, Json(q): Json<Leave>) -> Api<Json<Value>> {
    limit(&app, &ip, "carry", 60)?;
    if !q.identity.strip_prefix("0x").is_some_and(|h| hex(h, 40)) { return Err(err::coded(400, "E_ROOT")) }
    let mut m = waits(); let w = m.get_mut(&mark).filter(|w| w.root.is_none()).ok_or_else(nobody)?;
    w.root = Some(q.identity); Ok(Json(json!({})))
}
