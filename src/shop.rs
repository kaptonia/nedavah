//! Shops. Everything a shop sells and every order is on the chain; the trading kernel, the
//! Akhuzan Market's own code at a pinned revision, reads it. Three things are this site's: which
//! seller keys belong to which author (the author's Zikaron identity names them), who
//! judges for each shop, and the buyer's receipt on its way to the seller.
use crate::accounts::notice;
use crate::arbiters::{self, Seat};
use crate::config::Config;
use crate::db::now;
use crate::error::{self as err, Api};
use crate::identity::{self, Author};
use crate::receipts;
use crate::web::{limit, Me, Maybe, S};
use crate::App;
use akhuzan_market::{consts, crypto, db::Store, derive, index::{Follower, Net}, rpc::{http_client, Rpc}};
use anyhow::{anyhow, Result};
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

type Market = akhuzan_market::config::Config;
pub struct Kernel {
    cfg: Option<Market>,
    store: Option<Arc<Store>>,
    /// Each chain shops are on: its nodes and its USDC.
    nets: Vec<(u64, Rpc, String)>,
    /// What the chain says, whoever is to judge.
    snap: RwLock<Option<Arc<derive::Snapshot>>>,
    funds: Mutex<HashMap<(u64, String), (i64, u128)>>,
    /// Listings their sellers have taken down: chain, seller, terms. No case opens under them any more.
    down: RwLock<HashSet<(u64, String, String)>>,
    pub seal: crypto::RecordCipher,
}

impl Kernel {
    pub fn new(c: &Config) -> Result<Kernel> {
        let seal = crypto::RecordCipher::new(&c.secret_bytes().unwrap_or_default());
        if c.shops.is_empty() { return Ok(Kernel { cfg: None, store: None, nets: vec![], snap: RwLock::default(), funds: Mutex::default(), down: RwLock::default(), seal }) }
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
        let nets = m.chains.iter().map(|c| Ok((c.id, Rpc::new(http_client(Duration::from_secs(12))?, c.rpc.clone()), c.usdc.clone()))).collect::<Result<_>>()?;
        Ok(Kernel { cfg: Some(m), store: Some(store), nets, snap: RwLock::default(), funds: Mutex::default(), down: RwLock::default(), seal })
    }
    fn snap(&self) -> Option<Arc<derive::Snapshot>> { self.snap.read().ok()?.clone() }
    pub fn store(&self) -> Option<&Arc<Store>> { self.store.as_ref() }
    pub fn net(&self, chain: u64) -> Option<(&Rpc, &str)> { self.nets.iter().find(|n| n.0 == chain).map(|n| (&n.1, n.2.as_str())) }
    /// Whether the site has read this order's case.
    pub fn opened(&self, chain: u64, at: &str) -> bool { self.snap().is_some_and(|s| s.orders.iter().any(|o| o.chain == chain && o.instance == at)) }
    pub fn taken_down(&self, chain: u64, seller: &str, terms: &str) -> bool { self.down.read().is_ok_and(|d| d.contains(&(chain, seller.to_string(), terms.to_string()))) }
    pub fn chains(&self) -> Vec<akhuzan_market::config::Chain> { self.cfg.iter().flat_map(|c| c.chains.iter().cloned()).collect() }
}

struct Shop { open: bool, panel: Vec<Seat>, about: String }
fn shop(app: &App, root: &str) -> Option<Shop> {
    let (open, guild, panel, about): (bool, String, Option<String>, String) = app.db.run(|c| c.query_row("SELECT open,guild,panel,about FROM shops WHERE root=?", [root], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()).ok().flatten()?;
    let panel = panel.and_then(|p| serde_json::from_str(&p).ok()).unwrap_or_else(|| vec![if guild.is_empty() { arbiters::ours(app) } else { Seat { kind: "guild".into(), address: guild } }]);
    Some(Shop { open, panel, about })
}
/// The seller sees the shop also while it is closed.
pub fn kept_by(app: &App, root: &str) -> bool { shop(app, root).is_some() }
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
struct Changed { chain: u64, seller: String, buyer: String, title: String, at: String, /** The seller has heard of it already. */ known: bool, state: &'static str, until: Option<i64> }
/// Until when the buyer of a delivered order may confirm or ask for a refund.
/// Until when the seller of an open order has to deliver.
fn deliver_by(o: &derive::Order) -> Option<i64> { (o.status == "opened").then(|| o.events.iter().find(|e| e.k == "opened").map(|e| e.time + o.delivery_window as i64)).flatten() }
fn told_json(o: &derive::Order) -> Value { o.to_json(deliver_by(o), (o.status == "delivered").then(|| confirm_by(o)).flatten(), false) }
fn confirm_by(o: &derive::Order) -> Option<i64> { o.events.iter().rev().find(|e| e.k == "delivered").map(|e| e.time + o.confirm_window as i64) }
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
    let changed: Vec<Changed> = out.orders.iter().filter(|o| before.get(&o.instance).map(String::as_str) != Some(o.status)).map(|o| Changed { chain: o.chain, seller: o.seller.clone(), buyer: o.buyer.clone(), title: o.title.clone(), at: o.instance.clone(), known: before.contains_key(&o.instance) || receipts::told(app, &o.instance), state: state(o), until: (o.status == "delivered").then(|| confirm_by(o)).flatten() }).collect();
    let shelves = |a: &App| -> BTreeMap<String, String> { let roots: Vec<String> = a.db.run(|c| { let mut s = c.prepare("SELECT root FROM shops")?; let r = s.query_map([], |r| r.get(0))?.collect(); r }).unwrap_or_default(); roots.into_iter().filter_map(|r| { let s = shop(a, &r)?; let v = (items(a, &r), offered(a, &r), s.panel); Some((r, crypto::hex_encode(&crypto::sha256(json!(v).to_string().as_bytes())))) }).collect() };
    let had = shelves(app);
    if let Ok(mut d) = app.shop.down.write() { *d = std::mem::take(&mut inp.revoked) }
    if let Ok(mut m) = app.shop.snap.write() { *m = Some(out) }
    for (r, h) in shelves(app) { if had.get(&r) != Some(&h) { app.bus.say(format!("shop:{r}"), "shop", json!({"root": r})) } }
    if !changed.is_empty() { app.bus.say("shop:all", "shop", json!({})) }
    let whose = if was && !changed.is_empty() { buyers(app) } else { HashMap::new() };
    if was { for x in &changed {
        for (r, a) in owners(app, &x.seller) {
            app.bus.say(format!("shop:{r}"), "shop", json!({"root": r, "order": x.at}));
            for h in &a.here {
                if !x.known { notice(app, h, "order", json!({"title": x.title, "order": x.at, "chain": x.chain})) }
                // What the seller did is no news to the seller; what the buyer, the judge or the time did is.
                else if !["opened", "delivered"].contains(&x.state) { notice(app, h, "sale", json!({"title": x.title, "order": x.at, "chain": x.chain, "state": x.state})) }
            }
        }
        // The buyer may have closed every page of Eravon: the account the order was handed in with hears of it here.
        let mut to: BTreeSet<String> = app.db.run(|c| { let mut s = c.prepare("SELECT account FROM purchases WHERE order_address=?")?; let r = s.query_map([&x.at], |r| r.get(0))?.collect(); r }).unwrap_or_default();
        to.extend(whose.get(&x.buyer).into_iter().flatten().filter(|a| !sells(app, a, &x.seller)).cloned());
        for h in to { notice(app, &h, "bought", json!({"title": x.title, "order": x.at, "chain": x.chain, "state": x.state, "until": x.until})) }
    } }
    Ok(Some(mark))
}
/// Which accounts a buyer's key belongs to: those an order of that key was handed in with. An order
/// paid in the Eravon app leaves no receipt here, and by this it is found all the same.
fn buyers(app: &App) -> HashMap<String, BTreeSet<String>> {
    let Some(s) = app.shop.snap() else { return HashMap::new() };
    let v: Vec<(String, String)> = app.db.run(|c| { let mut s = c.prepare("SELECT account,order_address FROM purchases")?; let r = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect(); r }).unwrap_or_default();
    let by: HashMap<&str, &str> = s.orders.iter().map(|o| (o.instance.as_str(), o.buyer.as_str())).collect();
    let mut out: HashMap<String, BTreeSet<String>> = HashMap::new();
    for (a, at) in v { if let Some(b) = by.get(at.as_str()) { out.entry(b.to_string()).or_default().insert(a); } }
    out
}
/// Whether this account is the seller: a receipt reaches the seller too, and is no purchase there.
pub fn sells(app: &App, account: &str, seller: &str) -> bool { identity::root_of(app, account).and_then(|r| identity::kept(app, &r)).is_some_and(|k| k.0.shops.iter().any(|s| s == seller)) }
/// Authors whose identity names this seller key.
pub fn owners(app: &App, seller: &str) -> Vec<(String, Author)> {
    let v: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT root FROM roots WHERE author_json LIKE ?")?; let r = s.query_map([format!("%{seller}%")], |r| r.get(0))?.collect(); r }).unwrap_or_default();
    v.into_iter().filter_map(|r| identity::kept(app, &r).map(|k| (r, k.0))).filter(|(_, a)| a.shops.iter().any(|s| s == seller)).collect()
}

/// What stands behind a seller's promises: the smaller of what the fund holds and what the
/// standard may take from it.
async fn fund(app: &App, chain: u64, at: &str) -> Option<u128> {
    if let Some((t, v)) = app.shop.funds.lock().ok()?.get(&(chain, at.to_string())) { if now() - t < 8 { return Some(*v) } }
    let (rpc, usdc) = app.shop.net(chain)?;
    let w = |a: &str| format!("{:0>64}", a.trim_start_matches("0x"));
    let call = |d: String| async move { rpc.eth_call_once(usdc, &d).await.ok().and_then(|h| u128::from_str_radix(h.trim_start_matches("0x").trim_start_matches('0').get(..).filter(|s| !s.is_empty()).unwrap_or("0"), 16).ok().or(Some(u128::MAX))) };
    let v = call(format!("0x70a08231{}", w(at))).await?.min(call(format!("0xdd62ed3e{}{}", w(at), w(consts::LOGIC))).await?);
    app.shop.funds.lock().ok()?.insert((chain, at.to_string()), (now(), v));
    Some(v)
}

/// The orders and listings of this site's authors, as read from the chains, for a rehearsal's export.
pub fn held(app: &App) -> (Vec<Value>, Vec<Value>) {
    let Some(s) = app.shop.snap() else { return Default::default() };
    let ours = |seller: &str| !owners(app, seller).is_empty();
    (s.orders.iter().filter(|o| ours(&o.seller)).map(told_json).collect(), s.catalog["items"].as_array().into_iter().flatten().filter(|i| i["seller"].as_str().is_some_and(ours)).cloned().collect())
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
fn panel_of(app: &App, terms: &str) -> Vec<(Seat, String)> { app.shop.snap().iter().flat_map(|s| s.records.iter()).find(|r| r.l.terms_hash == terms).map(|r| r.l.panel.iter().map(|(j, a, q)| (Seat { kind: if *j { "judge" } else { "guild" }.into(), address: a.clone() }, q.clone())).collect()).unwrap_or_default() }
/// Whether the seller's deposit holds for one order at this price: for somebody at least of those
/// who may judge, since the buyer chooses among them. None: not known, and Eravon will say.
async fn backed(app: &App, chain: u64, at: &str, amount: u128, panel: &[(Seat, String)]) -> Option<bool> {
    let asks: Vec<Option<u128>> = panel.iter().map(|(s, q)| arbiters::rates(app, s, q).and_then(|r| r.deposit(amount))).collect();
    let least = asks.iter().flatten().min()?;
    let have = fund(app, chain, at).await?;
    if have >= *least { Some(true) } else if asks.iter().all(Option::is_some) { Some(false) } else { None }
}

/// Whether a price shown already carries freight.
fn posted(i: &Value) -> bool {
    let has = |x: &Value| x["freight"]["postage"].as_str().is_some_and(|p| p.chars().any(|c| ('1'..='9').contains(&c)));
    has(i) || i["parts"].as_array().is_some_and(|v| v.iter().any(has))
}
/// What is left of an item. A customer of a commission in three stages leaves three orders and takes
/// one place. What somebody has paid for and the seller has still to open counts as gone: the chain
/// counts an order only once it is open, and the one piece is on sale on every chain.
/// `held`: all there is left is paid for in this way.
fn stocked(app: &App, v: &mut [Value]) {
    let paid = receipts::spoken(app);
    let mut by: HashMap<(String, String), u64> = HashMap::new();
    if !paid.is_empty() { for r in app.shop.snap().iter().flat_map(|s| s.records.iter()).filter(|r| r.l.stage() <= 1) { if let Some(n) = paid.get(&(r.l.chain, r.l.terms_hash.clone())) { *by.entry((r.id.clone(), r.block.as_ref().and_then(|b| b.part.as_ref()).map(|p| p.option().to_string()).unwrap_or_default())).or_default() += n } } }
    for i in v {
        let id = i["id"].as_str().unwrap_or_default().to_string();
        let taken = |option: &str| by.get(&(id.clone(), option.to_string())).copied().unwrap_or(0);
        if i["parts"].as_array().is_some_and(|p| !p.is_empty()) {
            let mut left: BTreeMap<String, bool> = BTreeMap::new();
            let mut any = false;
            for p in i["parts"].as_array_mut().into_iter().flatten() {
                let option = p["option"].as_str().unwrap_or_default().to_string();
                let n = taken(&option);
                let gone = p["optionOpened"].as_u64().unwrap_or(0) + n;
                p["optionOpened"] = json!(gone);
                let over = p["soldOut"] == true || p["limit"]["max"].as_u64().is_some_and(|m| gone >= m);
                p["held"] = json!(n > 0 && over && p["soldOut"] != true);
                any |= p["held"] == true;
                let e = left.entry(option).or_insert(false);
                *e |= !over;
            }
            i["held"] = json!(any && left.values().all(|l| !l));
        } else if let Some(max) = i["limit"]["max"].as_u64() {
            let n = taken("");
            let had = if i["phases"].as_array().is_some_and(|p| p.len() > 1) { customers(app, &id) } else { i["limit"]["opened"].as_u64().unwrap_or(0) };
            i["limit"] = json!({"max": max, "opened": had + n, "left": max.saturating_sub(had + n)});
            i["held"] = json!(n > 0 && i["soldOut"] != true && had + n >= max);
        }
    }
}
/// Paid orders to be opened. Where more are paid than there are pieces, `only` says how many of them
/// the seller can still open; with none left they stand as those of a listing taken down.
fn waiting(app: &App, sellers: &[String]) -> Vec<Value> {
    let mut v = receipts::waiting(app, sellers, &opened_all(app));
    if v.is_empty() { return v }
    // By terms: what they sell a piece of, and how many pieces no case is open for.
    let mut room: HashMap<String, (String, u64)> = HashMap::new();
    for i in app.shop.snap().iter().flat_map(|s| s.catalog["items"].as_array().into_iter().flatten()) {
        let id = i["id"].as_str().unwrap_or_default();
        let many = i["phases"].as_array().is_some_and(|p| p.len() > 1);
        let mut put = |x: &Value, key: String, left: u64| for t in x["listings"].as_array().into_iter().flatten().filter_map(|l| l["termsHash"].as_str()) { room.insert(t.to_string(), (key.clone(), left)); };
        match i["parts"].as_array().filter(|p| !p.is_empty()) {
            Some(parts) => for p in parts { if let Some(m) = p["limit"]["max"].as_u64() { put(p, format!("{id} {}", p["option"].as_str().unwrap_or_default()), m.saturating_sub(p["optionOpened"].as_u64().unwrap_or(0))) } },
            None => if let Some(m) = i["limit"]["max"].as_u64() { put(&i["phases"][0], id.to_string(), m.saturating_sub(if many { customers(app, id) } else { i["limit"]["opened"].as_u64().unwrap_or(0) })) },
        }
    }
    let of = |w: &Value| w["terms"].as_str().and_then(|t| room.get(t)).filter(|_| w["down"] != true).cloned();
    let mut asked: HashMap<String, u64> = HashMap::new();
    for (k, _) in v.iter().filter_map(of) { *asked.entry(k).or_default() += 1 }
    for w in &mut v { if let Some((k, left)) = of(w) { if asked[&k] > left { if left == 0 { w["down"] = json!(true) } else { w["only"] = json!(left) } } } }
    v
}
pub async fn show(State(app): S, Maybe(me): Maybe, Path(root): Path<String>) -> Api<Json<Value>> {
    let root = root.to_lowercase();
    let own = me.as_ref().is_some_and(|m| identity::root_of(&app, m).as_deref() == Some(&root));
    let s = shop(&app, &root).unwrap_or(Shop { open: false, panel: vec![arbiters::ours(&app)], about: String::new() });
    if !own && !is_open(&app, &root) { return Err(err::missing("shop")) }
    let sellers = identity::kept(&app, &root).map(|a| a.0.shops).unwrap_or_default();
    let mut on = items(&app, &root);
    stocked(&app, &mut on);
    let v: Vec<Value> = on.iter().map(|i| json!({"id": i["id"], "title": i["title"], "price": i["price"], "priceTo": i["priceTo"], "kind": sort(i), "image": i["images"][0]["sha256"], "stages": i["phases"].as_array().map(Vec::len), "soldOut": i["soldOut"], "held": i["held"] == true, "posted": posted(i), "until": if own { i["phases"][0]["listings"][0]["expiry"].clone() } else { Value::Null }})).collect();
    let waiting = if own { waiting(&app, &sellers) } else { vec![] };
    Ok(Json(json!({"root": root, "open": s.open, "about": s.about, "panel": arbiters::told(&app, &s.panel), "items": v, "sellers": sellers, "mine": own, "waiting": waiting, "off": if own { refused(&app, &sellers) } else { vec![] }, "past": if own { past(&app, &sellers, &v) } else { vec![] }, "ready": app.shop.snap().is_some_and(|x| x.ready)})))
}
pub async fn item(State(app): S, Path((root, id)): Path<(String, String)>) -> Api<Json<Value>> {
    let root = root.to_lowercase();
    if !is_open(&app, &root) { return Err(err::missing("shop")) }
    // Taken down by this site: the page says so, and why.
    let rule: Option<String> = app.db.run(|c| c.query_row("SELECT rule FROM items_hidden WHERE id=?", [&id], |r| r.get(0)).optional())?;
    if let Some(rule) = rule.filter(|_| named(&app, &id).is_some_and(|(_, r)| r == root)) { return Ok(Json(json!({"hidden": rule}))) }
    let mut i = items(&app, &root).into_iter().find(|i| i["id"] == id.as_str()).ok_or_else(|| err::missing("item"))?;
    let kind = sort(&i);
    let panel = i["phases"][0]["listings"][0]["termsHash"].as_str().map(|t| panel_of(&app, t)).unwrap_or_default();
    let (mut short, mut known) = (false, true);
    let (mut phases, mut parts) = (i["phases"].take(), i["parts"].take());
    for p in phases.as_array_mut().into_iter().flatten().chain(parts.as_array_mut().into_iter().flatten()) {
        let amount: u128 = p["amount"].as_str().and_then(|a| a.parse().ok()).unwrap_or(0);
        for l in p["listings"].as_array_mut().into_iter().flatten() {
            let (Some(c), Some(f)) = (l["chain"].as_u64(), l["fund"].as_str().map(str::to_string)) else { continue };
            let who = l["termsHash"].as_str().map(|t| panel_of(&app, t)).unwrap_or_default();
            match backed(&app, c, &f, amount, &who).await { None => known = false, Some(ok) => { l["backed"] = json!(ok); short |= !ok; } }
        }
    }
    i["phases"] = phases;
    i["parts"] = parts;
    i["backed"] = json!(known && !short);
    stage_terms(&app, &mut i);
    i["kind"] = json!(kind);
    i["broad"] = json!(broad(&app, &id));
    stocked(&app, std::slice::from_mut(&mut i));
    if i["phases"].as_array().is_some_and(|p| p.len() > 1) { i["opened"] = json!(customers(&app, &id)) }
    i["short"] = json!(short);
    Ok(Json(json!({"item": i, "panel": arbiters::told_at(&app, &panel), "author": crate::works::author_json(&app, &root)})))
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
    let (mut phases, mut total, mut short, mut known) = (vec![], 0u128, false, true);
    let panel = panel_of(&app, &l[0].l.terms_hash);
    for n in 1..=stages {
        let mut of = l.iter().filter(|r| r.l.stage() == n);
        let Some(r) = of.clone().find(|r| r.on_sale).or_else(|| of.next()) else { continue };
        let amount: u128 = r.l.amount.parse().unwrap_or(0);
        total += amount;
        match backed(&app, r.l.chain, &r.l.fund, amount, &r.l.panel.iter().map(|(j, a, q)| (Seat { kind: if *j { "judge" } else { "guild" }.into(), address: a.clone() }, q.clone())).collect::<Vec<_>>()).await { None => known = false, Some(ok) => short |= !ok }
        let links: Vec<Value> = l.iter().filter(|x| x.l.stage() == n && x.on_sale && whole(x.l.chain)).map(|x| json!({"chain": x.l.chain, "payLink": x.l.pay_link()})).collect();
        phases.push(json!({"stage": n, "title": r.l.title, "price": akhuzan_market::num::price(&r.l.amount, consts::DECIMALS), "deliveryWindow": r.l.delivery_window, "delivery": r.l.delivery, "listings": links}));
    }
    // Paid and not opened yet: the buyer's receipt says so.
    let paid: Option<(i64, String)> = if order.is_some() { None } else { good.iter().filter_map(|t| receipts::paid_for(&app, t)).next() };
    let paid = paid.filter(|(_, at)| !snap.unopened.iter().any(|(o, _)| &o.instance == at));
    let open = phases.len() as u64 == stages && phases[0]["listings"].as_array().is_some_and(|x| !x.is_empty());
    Ok(Json(json!({"state": if order.is_some() { "taken" } else if paid.is_some() { "paid" } else if open { "open" } else if first.l.expiry as i64 <= now() || l.iter().all(|r| !r.on_sale) { "gone" } else { "waiting" },
        "description": first.l.description, "price": akhuzan_market::num::price(&total.to_string(), consts::DECIMALS), "physical": first.block.as_ref().is_some_and(|b| b.physical()), "phases": phases, "confirmWindow": first.l.confirm_window,
        "tiers": first.l.tiers.iter().map(|t| json!({"buyerBps": t.buyer_bps, "note": t.note})).collect::<Vec<_>>(), "expiry": first.l.expiry, "short": short, "backed": known && !short, "panel": arbiters::told_at(&app, &panel),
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

/// The orders whose cases the site has read.
fn opened_all(app: &App) -> BTreeSet<String> { app.shop.snap().iter().flat_map(|s| s.orders.iter()).map(|o| o.instance.clone()).collect() }
/// What a listing is called, also one put up in Eravon without this site's lines.
pub fn title_of(app: &App, terms: &str) -> String { app.shop.snap().and_then(|s| s.records.iter().find(|r| r.l.terms_hash == terms).map(|r| r.l.title.clone()).or_else(|| s.postings.iter().find(|p| p.terms_hash == terms).map(|p| p.title.clone()))).unwrap_or_default() }
/// How an order stands or ended. The contract ends a case nobody took the way it ends one whose judge
/// left; the log beside it tells the two apart. A case that lapses does so for want of a ruling, or
/// because its judge left.
fn state(o: &derive::Order) -> &'static str { match o.outcome { Some("resigned") => o.events.iter().rev().map(|e| e.k).find(|k| ["resigned", "unseated", "undrawn"].contains(k)).unwrap_or("resigned"), Some("lapsed") if o.lapse_cause == Some("resigned") => "left", Some("ruled") if o.refund_bps == Some(0) => "ruled-paid", Some("ruled") if o.refund_bps == Some(10_000) => "ruled-back", x => x.unwrap_or(o.status) } }
async fn order_json(app: &App, o: &derive::Order) -> Value {
    let mut v = told_json(o);
    if o.outcome.is_some() { v["outcome"] = json!(state(o)) }
    // The judge left and the terms closed the case: one thing that happened, not two, and nothing ran out.
    if o.lapse_cause == Some("resigned") { if let Some(e) = v["events"].as_array_mut() { e.retain(|e| e["k"] != "lapsed") } }
    let own = owners(app, &o.seller);
    // The kernel looks for the next stage among what is on the shelf; an offer never is.
    if o.quote && o.outcome == Some("released") && o.stage < o.stages {
        if let Some(r) = app.shop.snap().iter().flat_map(|s| s.records.iter()).find(|r| r.on_sale && r.id == o.item && r.l.seller == o.seller && r.l.stage() == o.stage + 1 && r.l.chain == o.chain) { v["nextStage"] = json!({"stage": o.stage + 1, "payLink": r.l.pay_link(), "openWindow": r.l.open_window}) }
    }
    v["root"] = json!(own.first().map(|x| x.0.clone()));
    v["shop"] = json!(own.first().and_then(|x| x.1.name.clone()));
    // The next stage is offered until this buyer has paid it; then the page leads there, and keeps
    // doing so once it is over: the kernel says nothing of a stage that is bought.
    if o.stage < o.stages {
        let all = app.shop.snap();
        let next = |r: &&derive::Rec| r.id == o.item && r.l.seller == o.seller && r.l.stage() == o.stage + 1;
        let from = |x: &derive::Order| x.events.first().map(|e| e.time);
        let mut paid: Option<String> = all.iter().flat_map(|s| s.orders.iter()).filter(|x| x.buyer == o.buyer && x.seller == o.seller && x.item == o.item && x.stage == o.stage + 1 && x.chain == o.chain && from(x) >= from(o)).max_by_key(|x| from(x)).map(|x| x.instance.clone());
        // A receipt says itself what it follows, so all of it has to fit, and the money be there.
        if paid.is_none() {
            paid = receipts::after(app, o.chain, &o.instance, &o.seller, &o.buyer).into_iter().find(|(_, terms)| all.iter().flat_map(|s| s.records.iter()).filter(next).any(|r| &r.l.terms_hash == terms)).map(|x| x.0);
        }
        let link = v["nextStage"]["payLink"].as_str().map(str::to_string);
        if let Some(p) = paid { v["nextStage"] = Value::Null; v["nextOrder"] = json!(p) }
        else if let Some(r) = link.and_then(|l| all.iter().flat_map(|s| s.records.iter()).filter(next).find(|r| r.l.pay_link() == l)) { v["nextStage"]["price"] = json!(akhuzan_market::num::price(&r.l.amount, consts::DECIMALS)); v["nextStage"]["title"] = json!(r.l.title.rsplit(" · ").next()); }
    }
    if let Some(r) = &o.ruling { if let Some(t) = app.shop.snap().iter().flat_map(|s| s.records.iter()).find(|x| x.l.terms_hash == o.terms_hash).and_then(|x| x.l.tiers.get(r.rung as usize).map(|t| t.note.clone())) { v["ruling"]["note"] = json!(t) } }
    v
}
#[derive(Deserialize)]
pub struct Which { order: Option<String>, #[serde(default)] mine: bool }
pub async fn orders(State(app): S, Maybe(me): Maybe, Query(q): Query<Which>) -> Api<Json<Value>> {
    let sellers = if q.mine { let m = me.as_deref().ok_or_else(err::auth)?; identity::root_of(&app, m).and_then(|r| identity::kept(&app, &r)).map(|k| k.0.shops).unwrap_or_default() } else { vec![] };
    let bought: Vec<Value> = match me.as_deref().filter(|_| q.mine) { None => vec![], Some(m) => app.db.run(|c| { let mut s = c.prepare("SELECT chain,order_address FROM purchases WHERE account=? ORDER BY at DESC LIMIT 200")?; let r = s.query_map([m], |r| Ok(json!({"chain": r.get::<_, i64>(0)?, "order": r.get::<_, String>(1)?})))?.collect(); r })? };
    let mut bought = bought;
    if let (Some(m), Some(s)) = (me.as_deref().filter(|_| q.mine), app.shop.snap()) {
        let keys = buyers(&app);
        let had: BTreeSet<String> = bought.iter().filter_map(|b| b["order"].as_str().map(str::to_string)).collect();
        bought.extend(s.orders.iter().filter(|o| !had.contains(&o.instance) && keys.get(&o.buyer).is_some_and(|a| a.contains(m)) && !sells(&app, m, &o.seller)).take(200).map(|o| json!({"chain": o.chain, "order": o.instance})));
    }
    let want: BTreeSet<String> = q.order.unwrap_or_default().split(',').take(200).map(str::to_lowercase).collect();
    let mut seen = BTreeSet::new();
    let mut v: Vec<(i64, Value)> = vec![];
    if let Some(s) = app.shop.snap() { for o in &s.orders { if (sellers.contains(&o.seller) || want.contains(&o.instance)) && seen.insert(o.instance.clone()) { v.push((o.events.first().map(|e| e.time).unwrap_or(0), order_json(&app, o).await)) } } }
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    Ok(Json(json!({"orders": v.into_iter().map(|x| x.1).collect::<Vec<_>>(), "waiting": waiting(&app, &sellers), "bought": bought})))
}
/// One order, opened or not: before it is opened, what its address holds says whether it is paid.
pub async fn order(State(app): S, Path((chain, at)): Path<(u64, String)>) -> Api<Json<Value>> {
    let at = at.to_lowercase();
    if let Some(s) = app.shop.snap() { if let Some(o) = s.orders.iter().find(|o| o.instance == at && o.chain == chain) { return Ok(Json(json!({"order": order_json(&app, o).await}))) } }
    // Paid back before a case opened: nothing is left to wait for.
    if let Some(s) = app.shop.snap() { if let Some((o, paid)) = s.unopened.iter().find(|(o, _)| o.instance == at && o.chain == chain) {
        let mut v = order_json(&app, o).await;
        // Given up before anything was paid: no money went back.
        if !paid { v["outcome"] = json!("withdrawn"); for e in v["events"].as_array_mut().into_iter().flatten() { if e["k"] == "refunded" { e["k"] = json!("withdrawn") } } }
        return Ok(Json(json!({"order": v})))
    } }
    let k = receipts::kept(&app, chain, &at)?.ok_or_else(|| err::missing("order"))?;
    let unread = |e: anyhow::Error| err::unread(e.to_string());
    let (rpc, usdc) = app.shop.net(chain).ok_or_else(|| err::form("chain"))?;
    let (stands, have) = (receipts::held(&app, chain, &at, &k.amount).await.map_err(unread)?, balance(rpc, usdc, &at).await.map_err(unread)?);
    let own = owners(&app, &k.seller);
    let paid = matches!(stands, receipts::Held::Paid | receipts::Held::Opened);
    Ok(Json(json!({"before": {"paid": paid, "returned": stands == receipts::Held::Back, "withdrawn": stands == receipts::Held::Back && !k.paid, "at": k.at, "late": k.open_by <= now() && have > 0, "down": app.shop.taken_down(chain, &k.seller, &k.terms), "openBy": k.open_by, "held": have.to_string(), "amount": k.amount, "price": akhuzan_market::num::price(&k.amount, consts::DECIMALS), "chain": chain, "order": at, "title": title_of(&app, &k.terms), "image": app.shop.snap().and_then(|s| s.postings.iter().find(|p| p.terms_hash == k.terms).and_then(|p| p.image.clone())), "root": own.first().map(|x| x.0.clone()), "shop": own.first().and_then(|x| x.1.name.clone())}})))
}
async fn balance(r: &Rpc, token: &str, a: &str) -> Result<u128> { let h = r.eth_call_once(token, &format!("0x70a08231{:0>64}", a.trim_start_matches("0x"))).await?; Ok(u128::from_str_radix(h.trim_start_matches("0x").trim_start_matches('0'), 16).unwrap_or(0)) }

#[cfg(test)]
mod tests {
    use super::*;
    /// Forms as the standard numbers them: 1, a judge who had the case left it; 0 and 3, nobody had taken it.
    #[test]
    fn a_case_nobody_took_is_not_a_judge_who_left() {
        for k in ["resigned", "unseated", "undrawn"] {
            let mut o: derive::Order = blank();
            o.outcome = Some("resigned"); o.status = "closed";
            o.events = ["opened", k, "closed"].into_iter().map(|k| derive::Event { k, time: 0, tx: String::new() }).collect();
            assert_eq!(state(&o), k);
        }
        let mut o = blank(); o.status = "closed"; o.outcome = Some("lapsed"); o.lapse_cause = Some("silent");
        assert_eq!(state(&o), "lapsed");
        o.lapse_cause = Some("resigned");
        assert_eq!(state(&o), "left");
        o.outcome = Some("ruled");
        for (bps, want) in [(0, "ruled-paid"), (10_000, "ruled-back"), (5000, "ruled")] { o.refund_bps = Some(bps); assert_eq!(state(&o), want); }
        let mut o = blank(); o.status = "delivered";
        assert_eq!(state(&o), "delivered");
    }
    fn blank() -> derive::Order { derive::Order { chain: 1, instance: String::new(), case_id: String::new(), item: String::new(), title: String::new(), image: None, stage: 1, stages: 1, seller: String::new(), buyer: String::new(), amount: "1".into(), terms_hash: String::new(), status: "opened", outcome: None, refund_bps: None, refund_cause: None, lapse_cause: None, disputed: false, closed_tx: None, closed_at: None, judge_paid: None, ruling: None, events: vec![], next_stage: None, delivery_window: 1, confirm_window: 1, sent: false, quote: false, source: Value::Null, proofs: vec![], assurance: "own", ship: Value::Null, hidden: false, goods_sha: String::new(), digest: None, sig: String::new() } }
}
