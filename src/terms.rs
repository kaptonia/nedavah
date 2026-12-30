//! Terms templates: what a creator fills in the same way item after item, kept under names of
//! their own, as an address book keeps addresses. One set of each kind is the default and a new
//! listing begins with it. Nothing here binds anybody: the listing does once it is on the chain,
//! so a change reaches only what is made afterwards.
use crate::db::now;
use crate::error::{self as err, Api};
use crate::resolve::clean;
use crate::web::{limit, Me, S};
use crate::{identity, App};
use akhuzan_market::consts::place_ok;
use akhuzan_market::crypto::{hex_encode, random};
use axum::extract::{Path, State};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const MOST: i64 = 20;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sending { to: Vec<String>, postage: String }
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stage { name: String, days: u32, #[serde(default)] note: String }
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Set {
    Goods { days: u32, confirm: u32, ladder: Vec<(String, u32)>, chains: Vec<u64>, from: String, freight: Vec<Sending>, elsewhere: String, duty: String, returns: u32 },
    Digital { days: u32, confirm: u32, ladder: Vec<(String, u32)>, chains: Vec<u64>, #[serde(rename = "use")] licence: String },
    Commission { confirm: u32, ladder: Vec<(String, u32)>, chains: Vec<u64>, stages: Vec<Stage>, revise: u32, over: String, #[serde(rename = "use")] licence: String, how: String, grant: bool },
}
impl Set {
    fn kind(&self) -> &'static str { match self { Set::Goods { .. } => "goods", Set::Digital { .. } => "digital", Set::Commission { .. } => "commission" } }
    /// The same limits as the listing form has.
    fn checked(mut self, app: &App) -> Api<Set> {
        let line = |s: &mut String, max: usize, empty: bool| { *s = clean(s, max); empty || !s.is_empty() };
        let days = |n: u32| (1..=180).contains(&n);
        let money = |v: &str| { let (a, b) = v.split_once('.').unwrap_or((v, "0")); !a.is_empty() && a.len() <= 6 && !b.is_empty() && b.len() <= 2 && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit()) };
        let (confirm, ladder, chains) = match &mut self { Set::Goods { confirm, ladder, chains, .. } | Set::Digital { confirm, ladder, chains, .. } | Set::Commission { confirm, ladder, chains, .. } => (*confirm, ladder, chains) };
        if !(1..=60).contains(&confirm) { return Err(err::form("confirm")) }
        // From nothing back to all of it back, each step more than the one before.
        if !(2..=16).contains(&ladder.len()) || ladder[0].1 != 0 || ladder[ladder.len() - 1].1 != 100 || ladder.windows(2).any(|w| w[0].1 >= w[1].1) || !ladder.iter_mut().all(|l| line(&mut l.0, 60, false)) { return Err(err::form("ladder")) }
        chains.sort_unstable();
        chains.dedup();
        if chains.is_empty() || chains.iter().any(|c| !app.cfg.shops.iter().any(|s| s.id == *c)) { return Err(err::form("chains")) }
        let ok = match &mut self {
            Set::Goods { days: d, from, freight, elsewhere, duty, returns, .. } => {
                let mut seen = BTreeSet::new();
                days(*d) && place_ok(from) && *returns <= confirm && ["no", "ask"].contains(&elsewhere.as_str()) && ["buyer", "paid"].contains(&duty.as_str()) && (1..=3).contains(&freight.len())
                    && freight.iter().all(|f| !f.to.is_empty() && money(&f.postage) && f.to.iter().all(|c| (c == "*" || place_ok(c)) && seen.insert(c.clone())))
            }
            Set::Digital { days: d, licence, .. } => days(*d) && ["personal", "commercial"].contains(&licence.as_str()),
            Set::Commission { stages, revise, over, licence, how, .. } => {
                line(over, 100, true) && *revise <= 50 && ["personal", "commercial", "exclusive"].contains(&licence.as_str()) && ["hand", "ai"].contains(&how.as_str()) && (2..=8).contains(&stages.len())
                    && stages.iter_mut().all(|s| days(s.days) && line(&mut s.name, 24, false) && line(&mut s.note, 300, true))
            }
        };
        if ok { Ok(self) } else { Err(err::form("terms")) }
    }
}

fn owner(app: &App, me: &str, root: &str) -> Api<String> { let root = root.to_lowercase(); if identity::root_of(app, me).as_deref() == Some(&root) { Ok(root) } else { Err(err::forbidden("not the author")) } }
fn all(app: &App, root: &str) -> Api<Json<Value>> {
    let v: Vec<Value> = app.db.run(|c| { let mut s = c.prepare("SELECT id,name,body,main FROM terms WHERE root=? ORDER BY kind, main DESC, at")?; let r = s.query_map([root], |r| Ok(json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "set": serde_json::from_str::<Value>(&r.get::<_, String>(2)?).unwrap_or_default(), "main": r.get::<_, bool>(3)?})))?.collect(); r })?;
    Ok(Json(json!({"terms": v})))
}
pub async fn list(State(app): S, Me(a): Me, Path(root): Path<String>) -> Api<Json<Value>> { let root = owner(&app, &a, &root)?; all(&app, &root) }
#[derive(Deserialize)]
pub struct Save { name: String, set: Value, #[serde(default)] main: bool }
fn read(app: &App, q: Save) -> Api<(String, &'static str, String, bool)> {
    let name = clean(&q.name, 24);
    if name.is_empty() { return Err(err::form("name")) }
    let set = serde_json::from_value::<Set>(q.set).map_err(|_| err::form("terms"))?.checked(app)?;
    Ok((name, set.kind(), serde_json::to_string(&set).map_err(anyhow::Error::from)?, q.main))
}
pub async fn add(State(app): S, Me(a): Me, Path(root): Path<String>, Json(q): Json<Save>) -> Api<Json<Value>> {
    limit(&app, &a, "terms", 60)?;
    let root = owner(&app, &a, &root)?;
    let (name, kind, body, main) = read(&app, q)?;
    let id = hex_encode(&random::<8>()?);
    // The first of its kind is the default without being asked to be.
    let full = app.db.tx(|c| -> rusqlite::Result<bool> {
        if c.query_row("SELECT count(*) FROM terms WHERE root=?", [&root], |r| r.get::<_, i64>(0))? >= MOST { return Ok(true) }
        let first = c.query_row("SELECT 1 FROM terms WHERE root=? AND kind=?", params![root, kind], |_| Ok(())).optional()?.is_none();
        if main { c.execute("UPDATE terms SET main=0 WHERE root=? AND kind=?", params![root, kind])?; }
        c.execute("INSERT INTO terms(id,root,kind,name,body,main,at) VALUES(?,?,?,?,?,?,?)", params![id, root, kind, name, body, main || first, now()])?;
        Ok(false)
    })?;
    if full { return Err(err::coded(409, "E_TERMS_FULL")) }
    all(&app, &root)
}
pub async fn change(State(app): S, Me(a): Me, Path((root, id)): Path<(String, String)>, Json(q): Json<Save>) -> Api<Json<Value>> {
    limit(&app, &a, "terms", 60)?;
    let root = owner(&app, &a, &root)?;
    let (name, kind, body, main) = read(&app, q)?;
    let there = app.db.tx(|c| -> rusqlite::Result<bool> {
        if c.execute("UPDATE terms SET name=?, body=? WHERE id=? AND root=? AND kind=?", params![name, body, id, root, kind])? == 0 { return Ok(false) }
        if main { c.execute("UPDATE terms SET main=(id=?) WHERE root=? AND kind=?", params![id, root, kind])?; }
        Ok(true)
    })?;
    if !there { return Err(err::missing("terms")) }
    all(&app, &root)
}
pub async fn choose(State(app): S, Me(a): Me, Path((root, id)): Path<(String, String)>) -> Api<Json<Value>> {
    let root = owner(&app, &a, &root)?;
    let n = app.db.run(|c| c.execute("UPDATE terms SET main=(id=?1) WHERE root=?2 AND kind=(SELECT kind FROM terms WHERE id=?1 AND root=?2)", params![id, root]))?;
    if n == 0 { return Err(err::missing("terms")) }
    all(&app, &root)
}
pub async fn remove(State(app): S, Me(a): Me, Path((root, id)): Path<(String, String)>) -> Api<Json<Value>> {
    let root = owner(&app, &a, &root)?;
    app.db.tx(|c| -> rusqlite::Result<()> {
        let gone: Option<(String, bool)> = c.query_row("SELECT kind,main FROM terms WHERE id=? AND root=?", params![id, root], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        c.execute("DELETE FROM terms WHERE id=? AND root=?", params![id, root])?;
        // The oldest that is left takes its place.
        if let Some((kind, true)) = gone { c.execute("UPDATE terms SET main=1 WHERE id=(SELECT id FROM terms WHERE root=? AND kind=? ORDER BY at LIMIT 1)", params![root, kind])?; }
        Ok(())
    })?;
    all(&app, &root)
}
