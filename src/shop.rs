//! Shops. Everything a shop sells and every order is on the chain; the trading kernel, the
//! Akhuzan Market's own code at a pinned revision, reads it. Three things are this site's: which
//! seller keys belong to which author (the author's Zikaron identity names them), who
//! judges for each shop, and the buyer's receipt on its way to the seller.
use crate::accounts::notice;
use crate::arbiters::{self, Seat};
use crate::config::Config;
use crate::db::now;
use crate::error::{self as err, Api, ApiError};
use crate::identity::{self, Author};
use crate::web::{limit, Me, Maybe, S};
use crate::App;
use akhuzan_market::{consts, crypto, db::Store, derive, index::{Follower, Net}, listing, receipts, rpc::Rpc};
use anyhow::{anyhow, Result};
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

type Market = akhuzan_market::config::Config;
pub struct Kernel {
    cfg: Option<Market>,
    store: Option<Arc<Store>>,
    /// What the chain says, whoever is to judge.
    snap: RwLock<Option<Arc<derive::Snapshot>>>,
    funds: Mutex<HashMap<(u64, String), (i64, u128)>>,
    seal: crypto::RecordCipher,
}

impl Kernel {
    pub fn new(c: &Config) -> Result<Kernel> {
        let seal = crypto::RecordCipher::new(&c.secret_bytes().unwrap_or_default());
        if c.shops.is_empty() { return Ok(Kernel { cfg: None, store: None, snap: RwLock::default(), funds: Mutex::default(), seal }) }
        let dir = c.data.join("shops");
        std::fs::create_dir_all(&dir)?;
        let q = |s: &str| json!(s).to_string();
        let mut t = format!("data_dir = {}\nweb_dir = {}\nsite_origin = {}\nsecret = {}\n", q(&dir.to_string_lossy()), q(&dir.to_string_lossy()), q(&c.origin), q(&c.secret));
        for x in &c.shops {
            let from = x.from.map(|f| format!("board_from = {f}\nlogic_from = {f}\n")).unwrap_or_default();
            t += &format!("[chains.c{}]\nid = {}\nname = {}\nname_zh = {}\nshort = {}\nshort_zh = {}\nexplorer = {}\nusdc = {}\nlogs = {}\nrpc = {}\n{from}confirmations = {}\n", x.id, x.id, q(&x.name_en), q(&x.name), q(&x.name_en), q(&x.name), q(if x.explorer.is_empty() { "https://example.org" } else { &x.explorer }), q(&x.usdc), json!(x.logs), json!(x.rpc), x.confirmations);
        }
        // Lets a listing's windows be counted in minutes, and refuses a main network once more.
        if let Some(r) = &c.rehearsal { t += &format!("[rehearsal]\ntoken = {}\n", q(&r.token)) }
        let mut m = Market::parse(&t).map_err(|e| anyhow!("the trading kernel's configuration: {e:#}"))?;
        m.guild.address = "*".into();
        let store = Store::open(&m.db_path(), 2)?;
        Ok(Kernel { cfg: Some(m), store: Some(store), snap: RwLock::default(), funds: Mutex::default(), seal })
    }
    fn snap(&self) -> Option<Arc<derive::Snapshot>> { self.snap.read().ok()?.clone() }
    pub fn chains(&self) -> Vec<akhuzan_market::config::Chain> { self.cfg.iter().flat_map(|c| c.chains.iter().cloned()).collect() }
}

struct Shop { open: bool, panel: Vec<Seat>, about: String }
fn shop(app: &App, root: &str) -> Option<Shop> {
    let (open, guild, panel, about): (bool, String, Option<String>, String) = app.db.run(|c| c.query_row("SELECT open,guild,panel,about FROM shops WHERE root=?", [root], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()).ok().flatten()?;
    let panel = panel.and_then(|p| serde_json::from_str(&p).ok()).unwrap_or_else(|| vec![if guild.is_empty() { arbiters::ours(app) } else { Seat { kind: "guild".into(), address: guild } }]);
    Some(Shop { open, panel, about })
}
pub fn is_open(app: &App, root: &str) -> bool { shop(app, root).is_some_and(|s| s.open) && crate::bindings::joined(app, root) }
/// Follows the chains and reads them anew when something happened, or when a
/// shop, a picture or an identity changed.
pub async fn run(app: Arc<App>) {
    let (Some(cfg), Some(store)) = (&app.shop.cfg, &app.shop.store) else { return };
    // Listings that lack the market's own lines are kept too, and told to their seller with the reason.
    let mut wide = cfg.clone();
    wide.admit_unmarked = true;
    let mut follow = Vec::new();
    for c in &cfg.chains { match Net::new(c) { Ok(n) => follow.push(Follower::new(c.clone(), Arc::new(n))), Err(e) => { tracing::error!("shops: {e:#}"); return } } }
    let mut seen = String::new();
    loop {
        let mut heads = Vec::new();
        for f in &mut follow { match f.round(store, &wide, None).await { Ok(r) => heads.push(r.head), Err(e) => { tracing::debug!("shops: {e:#}"); heads.push(0) } } }
        // Orders whose money went back before their case opened leave no case: whose they were is found out here.
        for f in &follow { if let Err(e) = f.look_into(store).await { tracing::debug!("shops, orders that ended unopened: {e:#}") } }
        match read_all(&app, cfg, store, &seen).await { Ok(Some(s)) => seen = s, Ok(None) => {} Err(e) => tracing::warn!("shops: {e:#}") }
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
}
async fn read_all(app: &Arc<App>, cfg: &Market, store: &Arc<Store>, seen: &str) -> Result<Option<String>> {
    let mut inp = store.read(|c| derive::load(c)).await?;
    let pics: Vec<(String, u32, u32)> = app.db.run(|c| { let mut s = c.prepare("SELECT sha,w,h FROM shop_images")?; let r = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect(); r })?;
    let mark = format!("{} {} {} {} {}", inp.postings.len(), inp.opened.len(), inp.logs.values().map(Vec::len).sum::<usize>(), inp.revoked.len() + inp.unopened.len(), pics.len());
    // Expiry moves with the clock alone, so once a minute it is read in any case.
    let mark = format!("{mark} {}", now() / 60);
    if mark == seen { return Ok(None) }
    for (s, w, h) in pics { inp.images.insert(s, (w, h)); }
    // Nothing waits for approval here; what breaks the site's rules is taken down after.
    let first = derive::derive(cfg, &inp);
    for mut n in first.new_reviews { if n.status != "invalid" { n.status = "pass".into(); } inp.reviews.insert(n.key.clone(), n); }
    let out = Arc::new(derive::derive(cfg, &inp));
    let before: BTreeMap<String, String> = app.shop.snap().iter().flat_map(|s| s.orders.iter()).map(|o| (o.instance.clone(), o.status.to_string())).collect();
    let was = !before.is_empty() || app.shop.snap().is_some();
    let changed: Vec<(String, String, String, bool)> = out.orders.iter().filter(|o| before.get(&o.instance).map(String::as_str) != Some(o.status)).map(|o| (o.seller.clone(), o.title.clone(), o.instance.clone(), before.contains_key(&o.instance))).collect();
    let shelves = |a: &App| -> BTreeMap<String, String> { let roots: Vec<String> = a.db.run(|c| { let mut s = c.prepare("SELECT root FROM shops")?; let r = s.query_map([], |r| r.get(0))?.collect(); r }).unwrap_or_default(); roots.into_iter().filter_map(|r| { let s = shop(a, &r)?; let v = (items(a, &r), offered(a, &r), s.panel); Some((r, crypto::hex_encode(&crypto::sha256(json!(v).to_string().as_bytes())))) }).collect() };
    let had = shelves(app);
    if let Ok(mut m) = app.shop.snap.write() { *m = Some(out) }
    for (r, h) in shelves(app) { if had.get(&r) != Some(&h) { app.bus.say(format!("shop:{r}"), "shop", json!({"root": r})) } }
    if !changed.is_empty() { app.bus.say("shop:all", "shop", json!({})) }
    if was { for (seller, title, at, old) in changed { let told = app.db.run(|c| c.query_row("SELECT 1 FROM receipts WHERE order_address=?", [&at], |_| Ok(())).optional()).ok().flatten().is_some(); for (r, a) in owners(app, &seller) { app.bus.say(format!("shop:{r}"), "shop", json!({"root": r, "order": at})); if !old && !told { for h in &a.here { notice(app, h, "order", json!({"title": title, "order": at})) } } } } }
    Ok(Some(mark))
}
/// Authors whose identity names this seller key.
fn owners(app: &App, seller: &str) -> Vec<(String, Author)> {
    let v: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT root FROM roots WHERE author_json LIKE ?")?; let r = s.query_map([format!("%{seller}%")], |r| r.get(0))?.collect(); r }).unwrap_or_default();
    v.into_iter().filter_map(|r| identity::kept(app, &r).map(|k| (r, k.0))).filter(|(_, a)| a.shops.iter().any(|s| s == seller)).collect()
}

/// What stands behind a seller's promises: the smaller of what the fund holds and what the
/// standard may take from it.
async fn fund(app: &App, chain: u64, at: &str) -> Option<u128> {
    if let Some((t, v)) = app.shop.funds.lock().ok()?.get(&(chain, at.to_string())) { if now() - t < 8 { return Some(*v) } }
    let c = app.chain(chain)?;
    let w = |a: &str| format!("{:0>64}", a.trim_start_matches("0x"));
    let call = |d: String| async move { c.rpc.eth_call_once(&c.cfg.usdc, &d).await.ok().and_then(|h| u128::from_str_radix(h.trim_start_matches("0x").trim_start_matches('0').get(..).filter(|s| !s.is_empty()).unwrap_or("0"), 16).ok().or(Some(u128::MAX))) };
    let v = call(format!("0x70a08231{}", w(at))).await?.min(call(format!("0xdd62ed3e{}{}", w(at), w(consts::LOGIC))).await?);
    app.shop.funds.lock().ok()?.insert((chain, at.to_string()), (now(), v));
    Some(v)
}

/// The orders and listings of this site's authors, as read from the chains, for a rehearsal's export.
pub fn held(app: &App) -> (Vec<Value>, Vec<Value>) {
    let Some(s) = app.shop.snap() else { return Default::default() };
    let ours = |seller: &str| !owners(app, seller).is_empty();
    (s.orders.iter().filter(|o| ours(&o.seller)).map(|o| o.to_json(None, None, false)).collect(), s.catalog["items"].as_array().into_iter().flatten().filter(|i| i["seller"].as_str().is_some_and(ours)).cloned().collect())
}
/// How far each of the shops' chains has been read.
pub async fn read_to(app: &App) -> Vec<Value> {
    let (Some(cfg), Some(store)) = (&app.shop.cfg, &app.shop.store) else { return vec![] };
    let r: Vec<(i64, i64)> = store.read(|c| { let mut s = c.prepare("SELECT chain, indexed FROM chain_heads")?; let r = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?; Ok::<_, anyhow::Error>(r) }).await.unwrap_or_default();
    cfg.chains.iter().map(|c| json!({"id": c.id, "name": c.name, "from": c.board_from, "readTo": r.iter().find(|x| x.0 == c.id as i64).map(|x| x.1)})).collect()
}

fn items(app: &App, root: &str) -> Vec<Value> {
    let Some((a, _, _)) = identity::kept(app, root) else { return vec![] };
    let Some(snap) = app.shop.snap() else { return vec![] };
    let hidden: BTreeSet<String> = app.db.run(|c| { let mut q = c.prepare("SELECT id FROM items_hidden")?; let r = q.query_map([], |r| r.get(0))?.collect(); r }).unwrap_or_default();
    snap.catalog["items"].as_array().into_iter().flatten().filter(|i| i["seller"].as_str().is_some_and(|s| a.shops.iter().any(|x| x == s)) && !hidden.contains(i["id"].as_str().unwrap_or(""))).cloned().collect()
}
/// What an item is called and whose it is, for a report about it.
pub fn named(app: &App, id: &str) -> Option<(String, String)> {
    let i = app.shop.snap().iter().flat_map(|s| s.catalog["items"].as_array().into_iter().flatten().cloned().collect::<Vec<_>>()).find(|i| i["id"] == id)?;
    Some((i["title"].as_str()?.to_string(), owners(app, i["seller"].as_str()?).first()?.0.clone()))
}
fn sort(i: &Value) -> &'static str { if i["phases"].as_array().is_some_and(|p| p.len() > 1) || i["category"].as_str().is_some_and(|c| c.starts_with("services/")) { "commission" } else if i["delivery"] == "digital" { "digital" } else { "goods" } }
/// Who may be drawn for a listing, as its seller signed it.
fn panel_of(app: &App, terms: &str) -> Vec<Seat> { app.shop.snap().iter().flat_map(|s| s.records.iter()).find(|r| r.l.terms_hash == terms).map(|r| r.l.panel.iter().map(|(j, a)| Seat { kind: if *j { "judge" } else { "guild" }.into(), address: a.clone() }).collect()).unwrap_or_default() }
/// Only our own guild's rates are known here; another's are read by Eravon.
fn sole(app: &App, panel: &[Seat]) -> bool { panel == [arbiters::ours(app)] }

pub async fn show(State(app): S, Maybe(me): Maybe, Path(root): Path<String>) -> Api<Json<Value>> {
    let root = root.to_lowercase();
    let own = me.as_ref().is_some_and(|m| identity::root_of(&app, m).as_deref() == Some(&root));
    let s = shop(&app, &root).unwrap_or(Shop { open: false, panel: vec![arbiters::ours(&app)], about: String::new() });
    if !own && !is_open(&app, &root) { return Err(err::missing("shop")) }
    let sellers = identity::kept(&app, &root).map(|a| a.0.shops).unwrap_or_default();
    let v: Vec<Value> = items(&app, &root).iter().map(|i| json!({"id": i["id"], "title": i["title"], "price": i["price"], "priceTo": i["priceTo"], "kind": sort(i), "image": i["images"][0]["sha256"], "stages": i["phases"].as_array().map(Vec::len), "soldOut": i["soldOut"], "until": if own { i["phases"][0]["listings"][0]["expiry"].clone() } else { Value::Null }})).collect();
    let waiting = if own { pending(&app, &sellers).await } else { vec![] };
    Ok(Json(json!({"root": root, "open": s.open, "about": s.about, "panel": arbiters::told(&app, &s.panel), "items": v, "sellers": sellers, "mine": own, "waiting": waiting, "off": if own { refused(&app, &sellers) } else { vec![] }, "past": if own { past(&app, &sellers, &v) } else { vec![] }, "ready": app.shop.snap().is_some_and(|x| x.ready)})))
}
pub async fn item(State(app): S, Path((root, id)): Path<(String, String)>) -> Api<Json<Value>> {
    let root = root.to_lowercase();
    if !is_open(&app, &root) { return Err(err::missing("shop")) }
    let mut i = items(&app, &root).into_iter().find(|i| i["id"] == id.as_str()).ok_or_else(|| err::missing("item"))?;
    let g = &app.cfg.guild;
    let kind = sort(&i);
    let panel = i["phases"][0]["listings"][0]["termsHash"].as_str().map(|t| panel_of(&app, t)).unwrap_or_default();
    let ours = sole(&app, &panel);
    let (mut short, mut known) = (false, ours);
    let (mut phases, mut parts) = (i["phases"].take(), i["parts"].take());
    for p in phases.as_array_mut().into_iter().flatten().chain(parts.as_array_mut().into_iter().flatten()) {
        let amount: u128 = p["amount"].as_str().and_then(|a| a.parse().ok()).unwrap_or(0);
        for l in p["listings"].as_array_mut().into_iter().flatten() {
            let (Some(c), Some(f)) = (l["chain"].as_u64(), l["fund"].as_str().map(str::to_string)) else { continue };
            if ours { match fund(&app, c, &f).await { None => known = false, Some(have) => { let ok = have >= amount * u128::from(g.premium_bps + g.fee_bps) / 10_000; l["backed"] = json!(ok); short |= !ok; } } }
        }
    }
    i["phases"] = phases;
    i["parts"] = parts;
    i["backed"] = json!(known && !short);
    stage_terms(&app, &mut i);
    i["kind"] = json!(kind);
    i["broad"] = json!(broad(&app, &id));
    // One customer of a commission in three stages leaves three orders and takes one place.
    if i["phases"].as_array().is_some_and(|p| p.len() > 1) { let n = customers(&app, &id); i["opened"] = json!(n); if let Some(max) = i["limit"]["max"].as_u64() { i["limit"] = json!({"max": max, "opened": n, "left": max.saturating_sub(n)}) } }
    i["short"] = json!(short);
    Ok(Json(json!({"item": i, "panel": arbiters::told(&app, &panel), "author": crate::works::author_json(&app, &root)})))
}

/// How many customers an item has had: its orders, or for a commission those of its first stage.
fn customers(app: &App, id: &str) -> u64 { let mut seen = BTreeSet::new(); app.shop.snap().iter().flat_map(|s| s.orders.iter()).filter(|o| o.item == id && o.stage <= 1 && seen.insert(o.instance.clone())).count() as u64 }
/// For the seller who changes an item or lists it again: all it says now, on the shelf or off it,
/// and how many it has sold, in all and of each variant. An item that names another account was
/// put up at the Akhuzan Market, whose own lines would be lost here.
pub async fn now_of(State(app): S, Me(a): Me, Path((root, id)): Path<(String, String)>) -> Api<Json<Value>> {
    let root = root.to_lowercase();
    if identity::root_of(&app, &a).as_deref() != Some(&root) { return Err(err::forbidden("not the author")) }
    if app.shop.snap().is_none() { return Err(err::unread("the chain is still being read")) }
    let sellers = identity::kept(&app, &root).map(|a| a.0.shops).unwrap_or_default();
    if let Some(snap) = app.shop.snap() {
        let mine: Vec<&derive::Rec> = snap.records.iter().filter(|r| r.id == id && sellers.contains(&r.l.seller)).collect();
        let Some(mut v) = (!mine.is_empty()).then(|| akhuzan_market::shop::content(&snap, &id)).flatten() else { return Err(err::missing("item")) };
        let first = mine.iter().filter(|r| r.l.stage() == 1).max_by_key(|r| (r.l.time, r.l.block, r.l.log_index));
        v["series"] = json!(first.and_then(|r| r.l.series.as_ref()).map(|s| s.id.clone()));
        v["market"] = json!(mine.iter().any(|r| foreign(r, &root)));
        v["opened"] = json!(customers(&app, &id));
        v["broad"] = json!(broad(&app, &id));
        if v["chains"].as_array().is_none_or(Vec::is_empty) { v["chains"] = json!(mine.iter().map(|r| r.l.chain).collect::<BTreeSet<_>>()) }
        return Ok(Json(v))
    }
    Err(err::missing("item"))
}
/// Whether the seller named the main category only. The market's format wants both, so the block
/// carries the first subcategory and a line of its own that says nobody chose it.
fn broad(app: &App, id: &str) -> bool { app.shop.snap().iter().flat_map(|s| s.records.iter()).filter(|r| r.id == id).max_by_key(|r| (r.l.time, r.l.block, r.l.log_index)).and_then(|r| r.l.goods.as_deref()).is_some_and(|g| g.lines().any(|l| l == "broad 1")) }
fn foreign(r: &derive::Rec, root: &str) -> bool { r.block.as_ref().is_some_and(|b| b.source.is_some() || b.account.as_deref().is_some_and(|a| a != root)) }
/// Items of these keys that are no longer on the shelf: taken down or run out.
fn past(app: &App, sellers: &[String], on: &[Value]) -> Vec<Value> {
    let mut l: BTreeMap<String, (i64, String)> = BTreeMap::new();
    if let Some(snap) = app.shop.snap() { for r in snap.records.iter().filter(|r| r.l.stage() == 1 && sellers.contains(&r.l.seller) && r.block.as_ref().is_some_and(|b| b.quote.is_none() && b.source.is_none()) && !on.iter().any(|i| i["id"] == r.id.as_str())) { let t = r.block.as_ref().map(|b| b.item_title(&r.l.title)).unwrap_or(&r.l.title).to_string(); let e = l.entry(r.id.clone()).or_insert((r.l.time, t.clone())); if r.l.time > e.0 { *e = (r.l.time, t) } } }
    let mut v: Vec<_> = l.into_iter().filter(|(id, _)| app.db.run(|c| c.query_row("SELECT 1 FROM items_hidden WHERE id=?", [id], |_| Ok(())).optional()).ok().flatten().is_none()).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    v.into_iter().take(60).map(|(id, (at, title))| json!({"id": id, "title": title, "at": at})).collect()
}

// ---------- a price for one buyer

/// Postings that answer one conversation's question. They stand on the chain like any other and
/// on no shelf: the way to one is the number in the card the seller sent.
fn offered(app: &App, root: &str) -> Vec<String> {
    let sellers = identity::kept(app, root).map(|a| a.0.shops).unwrap_or_default();
    app.shop.snap().map(|x| x.postings.iter().filter(|p| p.quote.is_some() && sellers.contains(&p.seller)).map(|p| format!("{}{}", p.terms_hash, p.on_sale)).collect()).unwrap_or_default()
}
pub async fn offer(State(app): S, Path((root, number)): Path<(String, String)>) -> Api<Json<Value>> {
    let root = root.to_lowercase();
    if !is_open(&app, &root) { return Err(err::missing("shop")) }
    let sellers = identity::kept(&app, &root).map(|a| a.0.shops).unwrap_or_default();
    let snap = app.shop.snap().ok_or_else(|| err::unread("the chain is still being read"))?;
    let good: BTreeSet<&str> = snap.postings.iter().filter(|p| p.quote.as_deref() == Some(&number) && sellers.contains(&p.seller) && p.result == "quote").map(|p| p.terms_hash.as_str()).collect();
    let mut l: Vec<&derive::Rec> = snap.records.iter().filter(|r| r.kept && good.contains(r.l.terms_hash.as_str())).collect();
    if l.is_empty() { return Ok(Json(json!({"state": "waiting"}))) }
    l.sort_by_key(|r| (r.l.stage(), r.l.chain, std::cmp::Reverse((r.l.time, r.l.block, r.l.log_index))));
    let order = snap.orders.iter().find(|o| o.stage <= 1 && good.contains(o.terms_hash.as_str()));
    let (first, stages) = (l[0], l[0].l.stages());
    // Every stage has to be there, or the buyer would enter an agreement with a part missing.
    let whole = |chain: u64| (1..=stages).all(|n| l.iter().any(|r| r.on_sale && r.l.chain == chain && r.l.stage() == n));
    let (mut phases, mut total, mut short, mut known) = (vec![], 0u128, false, sole(&app, &panel_of(&app, &l[0].l.terms_hash)));
    let (ours, panel) = (known, panel_of(&app, &l[0].l.terms_hash));
    for n in 1..=stages {
        let mut of = l.iter().filter(|r| r.l.stage() == n);
        let Some(r) = of.clone().find(|r| r.on_sale).or_else(|| of.next()) else { continue };
        let amount: u128 = r.l.amount.parse().unwrap_or(0);
        total += amount;
        if ours { match fund(&app, r.l.chain, &r.l.fund).await { None => known = false, Some(have) => short |= have < amount * u128::from(app.cfg.guild.premium_bps + app.cfg.guild.fee_bps) / 10_000 } }
        let links: Vec<Value> = l.iter().filter(|x| x.l.stage() == n && x.on_sale && whole(x.l.chain)).map(|x| json!({"chain": x.l.chain, "payLink": x.l.pay_link()})).collect();
        phases.push(json!({"stage": n, "title": r.l.title, "price": akhuzan_market::num::price(&r.l.amount, consts::DECIMALS), "deliveryWindow": r.l.delivery_window, "delivery": r.l.delivery, "listings": links}));
    }
    // Paid and not opened yet: the buyer's receipt says so.
    let paid: Option<(i64, String)> = if order.is_some() { None } else { good.iter().filter_map(|t| app.db.run(|c| c.query_row("SELECT chain,order_address FROM receipts WHERE terms=? ORDER BY at DESC LIMIT 1", [t], |r| Ok((r.get(0)?, r.get(1)?))).optional()).ok().flatten()).next() };
    let paid = paid.filter(|(_, at)| !snap.unopened.iter().any(|(o, _)| &o.instance == at));
    let open = phases.len() as u64 == stages && phases[0]["listings"].as_array().is_some_and(|x| !x.is_empty());
    Ok(Json(json!({"state": if order.is_some() { "taken" } else if paid.is_some() { "paid" } else if open { "open" } else if first.l.expiry as i64 <= now() || l.iter().all(|r| !r.on_sale) { "gone" } else { "waiting" },
        "description": first.l.description, "price": akhuzan_market::num::price(&total.to_string(), consts::DECIMALS), "physical": first.block.as_ref().is_some_and(|b| b.physical()), "phases": phases, "confirmWindow": first.l.confirm_window,
        "tiers": first.l.tiers.iter().map(|t| json!({"buyerBps": t.buyer_bps, "note": t.note})).collect::<Vec<_>>(), "expiry": first.l.expiry, "short": short, "backed": known && !short, "panel": arbiters::told(&app, &panel),
        "order": order.map(|o| json!({"chain": o.chain, "order": o.instance})).or(paid.map(|(c, o)| json!({"chain": c, "order": o})))})))
}
/// Each stage is a case of its own under its own text. Where a later stage says something else
/// than the first, its text goes with it, so that the page shows what will be judged.
fn stage_terms(app: &App, i: &mut Value) {
    let text = |t: &str| app.shop.snap().iter().flat_map(|s| s.records.iter()).find(|r| r.l.terms_hash == t).map(|r| { let d = r.l.description.trim(); let d = d.strip_prefix(r.l.title.as_str()).unwrap_or(d); d.trim().to_string() });
    let first = i["phases"][0]["listings"][0]["termsHash"].as_str().and_then(text);
    for p in i["phases"].as_array_mut().into_iter().flatten().skip(1) {
        let t = p["listings"][0]["termsHash"].as_str().and_then(text);
        if t != first { p["terms"] = json!(t) }
    }
}
/// Listings of this shop that are on the chain and not on its shelf, with the reason.
fn refused(app: &App, sellers: &[String]) -> Vec<Value> {
    let Some(snap) = app.shop.snap() else { return vec![] };
    let t = now();
    // A newer posting of the same stage or combination replaces an older one; one line an item.
    let (mut seen, mut named) = (BTreeSet::new(), BTreeSet::new());
    snap.postings.iter().filter(|p| sellers.contains(&p.seller) && p.expiry > t && p.quote.is_none() && !p.hidden).filter(|p| { let own = p.own_item.clone().or_else(|| p.item.clone()).unwrap_or_else(|| p.terms_hash.clone()); let stage = snap.records.iter().find(|r| r.l.terms_hash == p.terms_hash).map(|r| r.l.stage()); let new = seen.insert((p.chain, own.clone(), stage, p.part.clone())); new && !p.codes.is_empty() && p.result == "invalid" && named.insert(own) }).take(10).map(|p| json!({"title": p.title, "at": p.time, "codes": p.codes})).collect()
}

#[derive(Deserialize)]
pub struct Save { open: bool, about: String, /** Left out, it stays as it was. */ panel: Option<Vec<Seat>> }
pub async fn save(State(app): S, Me(a): Me, Path(root): Path<String>, Json(q): Json<Save>) -> Api<Json<Value>> {
    limit(&app, &a, "shop", 20)?;
    let root = root.to_lowercase();
    if identity::root_of(&app, &a).as_deref() != Some(&root) { return Err(err::forbidden("not the author")) }
    if !crate::bindings::of_root(&app, &root).iter().any(|b| b.state == "ok") { return Err(err::forbidden("not verified")) }
    let panel = match q.panel { Some(p) => arbiters::chosen(&app, p).await?, None => shop(&app, &root).map(|s| s.panel).unwrap_or_else(|| vec![arbiters::ours(&app)]) };
    let panel = serde_json::to_string(&panel).map_err(anyhow::Error::from)?;
    let about: String = q.about.lines().map(|l| crate::resolve::clean(l, 300)).collect::<Vec<_>>().join("\n").trim().chars().take(500).collect();
    app.db.tx(|c| -> rusqlite::Result<()> {
        c.execute("INSERT INTO shops(root,open,guild,panel,about,at) VALUES(?1,?2,'',?3,?4,?5) ON CONFLICT(root) DO UPDATE SET open=?2, panel=?3, about=?4", params![root, q.open, panel, about, now()])?;
        Ok(())
    })?;
    app.bus.say(format!("shop:{root}"), "shop", json!({"root": root}));
    app.bus.say(format!("author:{root}"), "author", json!({"root": root}));
    show(State(app), Maybe(Some(a)), Path(root)).await
}
// ---------- pictures of what is sold; the chain carries their fingerprints

pub async fn image(State(app): S, Me(a): Me, body: Bytes) -> Api<Json<Value>> {
    limit(&app, &a, "image", 30)?;
    if identity::root_of(&app, &a).is_none() { return Err(err::forbidden("authors only")) }
    if body.len() > 4 << 20 || !body.starts_with(&[0xff, 0xd8]) { return Err(err::form("jpeg")) }
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(&body)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok()).filter(|(w, h)| *w <= 4000 && *h <= 4000).ok_or_else(|| err::form("jpeg"))?;
    let sha = crypto::hex_encode(&crypto::sha256(&body));
    let dir = app.cfg.data.join("shops/pictures");
    tokio::fs::create_dir_all(&dir).await.map_err(anyhow::Error::from)?;
    tokio::fs::write(dir.join(&sha), &body).await.map_err(anyhow::Error::from)?;
    app.db.run(|c| c.execute("INSERT OR IGNORE INTO shop_images VALUES(?,?,?)", params![sha, w, h]))?;
    Ok(Json(json!({"sha": sha, "w": w, "h": h})))
}
pub async fn picture(State(app): S, Path(sha): Path<String>) -> Api<Response> {
    let s = sha.trim_end_matches(".jpg");
    if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(err::missing("picture")) }
    let b = tokio::fs::read(app.cfg.data.join("shops/pictures").join(s)).await.map_err(|_| err::missing("picture"))?;
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")], b).into_response())
}

// ---------- orders

/// A paid order leaves no log until the seller opens it, so the seller's Eravon cannot see it by
/// itself: the buyer hands the receipt over here, and it waits, sealed, for the seller.
#[derive(Deserialize)]
pub struct Receipt { receipt: String }
pub async fn receipt(State(app): S, Maybe(me): Maybe, axum::Extension(crate::web::Visitor(ip)): axum::Extension<crate::web::Visitor>, Json(q): Json<Receipt>) -> Api<Json<Value>> {
    limit(&app, &ip, "receipt", 12)?;
    let t = q.receipt.trim();
    let all = receipts::read(t).ok_or_else(|| err::coded(422, "E_RECEIPT"))?;
    let store = app.shop.store.clone().ok_or_else(|| err::missing("shops"))?;
    let mut out = vec![];
    for r in &all {
        let k = r.terms_hash.clone();
        let docs: Vec<(i64, String, Vec<u8>)> = store.read(move |c| -> Result<Vec<(i64, String, Vec<u8>)>> { let mut s = c.prepare("SELECT chain,poster,document FROM postings WHERE key=?")?; let r = s.query_map([k], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?; Ok(r) }).await?;
        for (chain, seller, doc) in docs {
            let own = owners(&app, &seller);
            let Some(terms) = serde_json::from_slice::<Value>(&doc).ok().and_then(|d| d["terms"]["inline_md"].as_str().and_then(|m| listing::terms_block(m).ok())) else { continue };
            let Some(at) = receipts::address(&terms, r).filter(|_| !own.is_empty()) else { continue };
            let c = app.chain(chain as u64).ok_or_else(|| err::form("chain"))?;
            let there = app.shop.snap().iter().any(|s| s.orders.iter().any(|o| o.instance == at));
            let price: u128 = terms.get("amount").and_then(Value::as_str).and_then(|a| a.parse().ok()).ok_or_else(|| err::coded(422, "E_RECEIPT"))?;
            let held = if there { price } else { balance(&c.rpc, &c.cfg.usdc, &at).await.map_err(|e| err::unread(e.to_string()))? };
            if held == 0 { return Err(err::coded(422, "E_NOT_PAID")) }
            // The seller's program opens nothing that is not paid in full.
            if held < price { return Err(ApiError::new(422, "E_PART_PAID", (price - held).to_string())) }
            let said = r.text.strip_prefix("eravon-receipt:").and_then(|b| { use base64::Engine; base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(b).ok() }).and_then(|b| serde_json::from_slice::<Value>(&b).ok()).unwrap_or_default();
            let (prev, buyer) = (said["prev"].as_str().map(str::to_lowercase), said["buyerKey"].as_str().map(str::to_lowercase));
            let s = app.shop.seal.seal(&seller, t.as_bytes())?;
            let new = app.db.run(|c| c.execute("INSERT OR IGNORE INTO receipts(chain,order_address,terms,seller,box,nonce,account,prev,buyer,amount,at) VALUES(?,?,?,?,?,?,?,?,?,?,?)", params![chain, at, r.terms_hash, seller, s.body, s.nonce, me, prev, buyer, price.to_string(), now()]))? > 0;
            let title = title_of(&app, &r.terms_hash);
            for (root, a) in own { app.bus.say(format!("shop:{root}"), "shop", json!({"root": root, "order": at})); for h in a.here.iter().filter(|_| new) { notice(&app, h, "order", json!({"title": title, "order": at})) } }
            out.push(json!({"chain": chain, "order": at}));
        }
    }
    if out.is_empty() { return Err(err::coded(422, "E_NO_LISTING")) }
    Ok(Json(json!({"orders": out})))
}
fn title_of(app: &App, terms: &str) -> String { app.shop.snap().iter().flat_map(|s| s.records.iter()).find(|r| r.l.terms_hash == terms).map(|r| r.l.title.clone()).unwrap_or_default() }
/// Receipts whose orders are not on chain yet, for the seller to open in Eravon.
async fn pending(app: &App, sellers: &[String]) -> Vec<Value> {
    let have: BTreeSet<String> = app.shop.snap().iter().flat_map(|s| s.orders.iter()).map(|o| o.instance.clone()).collect();
    let mut out = vec![];
    for s in sellers {
        let v: Vec<(i64, String, String, Vec<u8>, Vec<u8>, i64, String)> = app.db.run(|c| { let mut q = c.prepare("SELECT chain,order_address,terms,box,nonce,at,amount FROM receipts WHERE seller=? ORDER BY at DESC LIMIT 200")?; let r = q.query_map([s], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect(); r }).unwrap_or_default();
        for (chain, at, terms, b, n, t, price) in v { if have.contains(&at) || now() - t > 14 * 86400 { continue }
            // Paid in full and still there: a buyer may have taken the money back.
            if let Some(c) = app.chain(chain as u64) { if balance(&c.rpc, &c.cfg.usdc, &at).await.is_ok_and(|h| h < price.parse().unwrap_or(1)) { continue } } if let Ok(x) = app.shop.seal.open(s, &n, &b) { out.push(json!({"chain": chain, "order": at, "title": title_of(app, &terms), "at": t, "receipt": String::from_utf8_lossy(&x)})) } }
    }
    out
}
async fn order_json(app: &App, o: &derive::Order) -> Value {
    let mut v = o.to_json(None, None, false);
    let own = owners(app, &o.seller);
    // The kernel looks for the next stage among what is on the shelf; an offer never is.
    if o.quote && o.outcome == Some("released") && o.stage < o.stages {
        if let Some(r) = app.shop.snap().iter().flat_map(|s| s.records.iter()).find(|r| r.on_sale && r.id == o.item && r.l.seller == o.seller && r.l.stage() == o.stage + 1 && r.l.chain == o.chain) { v["nextStage"] = json!({"stage": o.stage + 1, "payLink": r.l.pay_link(), "openWindow": r.l.open_window}) }
    }
    v["root"] = json!(own.first().map(|x| x.0.clone()));
    v["shop"] = json!(own.first().and_then(|x| x.1.name.clone()));
    // The next stage is offered until this buyer has paid it; then the page leads there.
    if let Some(link) = v["nextStage"]["payLink"].as_str().map(str::to_string) {
        let all = app.shop.snap();
        let next = |r: &&derive::Rec| r.id == o.item && r.l.seller == o.seller && r.l.stage() == o.stage + 1;
        let mut paid: Option<String> = all.iter().flat_map(|s| s.orders.iter()).filter(|x| x.buyer == o.buyer && x.item == o.item && x.stage == o.stage + 1 && x.chain == o.chain && x.outcome != Some("refunded") && x.events.first().map(|e| e.time) >= o.events.first().map(|e| e.time)).map(|x| x.instance.clone()).next();
        // A receipt says itself what it follows, so all of it has to fit, and the money be there.
        if paid.is_none() {
            let l: Vec<(String, String, String)> = app.db.run(|c| { let mut s = c.prepare("SELECT order_address,terms,amount FROM receipts WHERE prev=? AND chain=? AND seller=? AND buyer=? LIMIT 5")?; let r = s.query_map(params![o.instance, o.chain as i64, o.seller, o.buyer], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect(); r }).unwrap_or_default();
            for (at, terms, price) in l {
                if !all.iter().flat_map(|s| s.records.iter()).filter(next).any(|r| r.l.terms_hash == terms) { continue }
                if let Some(c) = app.chain(o.chain) { if balance(&c.rpc, &c.cfg.usdc, &at).await.is_ok_and(|h| h >= price.parse().unwrap_or(u128::MAX)) { paid = Some(at); break } }
            }
        }
        if let Some(p) = paid { v["nextStage"] = Value::Null; v["nextOrder"] = json!(p) }
        else if let Some(r) = all.iter().flat_map(|s| s.records.iter()).filter(next).find(|r| r.l.pay_link() == link) { v["nextStage"]["price"] = json!(akhuzan_market::num::price(&r.l.amount, consts::DECIMALS)); v["nextStage"]["title"] = json!(r.l.title.rsplit(" · ").next()); }
    }
    if let Some(r) = &o.ruling { if let Some(t) = app.shop.snap().iter().flat_map(|s| s.records.iter()).find(|x| x.l.terms_hash == o.terms_hash).and_then(|x| x.l.tiers.get(r.rung as usize).map(|t| t.note.clone())) { v["ruling"]["note"] = json!(t) } }
    v
}
#[derive(Deserialize)]
pub struct Which { order: Option<String>, #[serde(default)] mine: bool }
pub async fn orders(State(app): S, Maybe(me): Maybe, Query(q): Query<Which>) -> Api<Json<Value>> {
    let sellers = if q.mine { let m = me.as_deref().ok_or_else(err::auth)?; identity::root_of(&app, m).and_then(|r| identity::kept(&app, &r)).map(|k| k.0.shops).unwrap_or_default() } else { vec![] };
    let bought: Vec<Value> = match me.as_deref().filter(|_| q.mine) { None => vec![], Some(m) => app.db.run(|c| { let mut s = c.prepare("SELECT chain,order_address FROM receipts WHERE account=? ORDER BY at DESC LIMIT 200")?; let r = s.query_map([m], |r| Ok(json!({"chain": r.get::<_, i64>(0)?, "order": r.get::<_, String>(1)?})))?.collect(); r })? };
    let want: BTreeSet<String> = q.order.unwrap_or_default().split(',').take(200).map(str::to_lowercase).collect();
    let mut seen = BTreeSet::new();
    let mut v: Vec<(i64, Value)> = vec![];
    if let Some(s) = app.shop.snap() { for o in &s.orders { if (sellers.contains(&o.seller) || want.contains(&o.instance)) && seen.insert(o.instance.clone()) { v.push((o.events.first().map(|e| e.time).unwrap_or(0), order_json(&app, o).await)) } } }
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    Ok(Json(json!({"orders": v.into_iter().map(|x| x.1).collect::<Vec<_>>(), "waiting": pending(&app, &sellers).await, "bought": bought})))
}
/// One order, opened or not: before it is opened, what its address holds says whether it is paid.
pub async fn order(State(app): S, Path((chain, at)): Path<(u64, String)>) -> Api<Json<Value>> {
    let at = at.to_lowercase();
    if let Some(s) = app.shop.snap() { if let Some(o) = s.orders.iter().find(|o| o.instance == at && o.chain == chain) { return Ok(Json(json!({"order": order_json(&app, o).await}))) } }
    // Paid back before a case opened: nothing is left to wait for.
    if let Some(s) = app.shop.snap() { if let Some((o, _)) = s.unopened.iter().find(|(o, _)| o.instance == at && o.chain == chain) { return Ok(Json(json!({"order": order_json(&app, o).await}))) } }
    let r: Option<(String, String, String)> = app.db.run(|c| c.query_row("SELECT terms,seller,amount FROM receipts WHERE chain=? AND order_address=?", params![chain as i64, at], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional())?;
    let (terms, seller, price) = r.ok_or_else(|| err::missing("order"))?;
    let c = app.chain(chain).ok_or_else(|| err::form("chain"))?;
    let held = balance(&c.rpc, &c.cfg.usdc, &at).await.map_err(|e| err::unread(e.to_string()))?;
    let own = owners(&app, &seller);
    Ok(Json(json!({"before": {"paid": held >= price.parse().unwrap_or(1), "returned": held == 0, "held": held.to_string(), "amount": price, "chain": chain, "order": at, "title": title_of(&app, &terms), "root": own.first().map(|x| x.0.clone()), "shop": own.first().and_then(|x| x.1.name.clone())}})))
}
async fn balance(r: &Rpc, token: &str, a: &str) -> Result<u128> { let h = r.eth_call_once(token, &format!("0x70a08231{:0>64}", a.trim_start_matches("0x"))).await?; Ok(u128::from_str_radix(h.trim_start_matches("0x").trim_start_matches('0'), 16).unwrap_or(0)) }
