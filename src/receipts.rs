//! Receipts. A buyer pays into the address an order will have, and until its case opens nothing on
//! the chain says so: the seller's Eravon knows the order from the receipt the buyer's Eravon
//! writes. The site carries it. Nobody signs in to hand one in; the buyer's signature on it and the
//! chain answer for it.
//!
//! A receipt may come before the money: a buyer who then closes the page has lost nothing. It waits
//! here, and the seller hears of it when the price has arrived. It names the buyer's key and where
//! money goes back to, which the chain does not show before the case opens, so it is sealed at
//! rest, given to the seller and to the buyer's own key alone, and forgotten once the case is open,
//! the money is back or the time to open has passed with nothing there. Money that is still there
//! by then is the buyer's to take back, and for that the receipt is needed: it stays, for the buyer
//! alone, until the money is gone, a year at most.
use crate::accounts::notice;
use crate::db::now;
use crate::error::{self as err, Api};
use crate::shop::{owners, sells, title_of};
use crate::web::{limit, Maybe, Me, Visitor, S};
use crate::App;
use akhuzan_market::{consts, crypto, eth, index, listing, num, receipts as form, receipts::Receipt};
pub use akhuzan_market::receipts::Held;
use anyhow::{anyhow, Result};
use axum::extract::State;
use axum::{Extension, Json};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// A balance read as short this soon after the money was seen may be a node that is behind.
const FRESH: i64 = 300;
/// Receipts that wait for their money: new ones a visitor may leave in a day, and all there is room for.
const WAITING_A_DAY: u32 = 200;
const WAITING: i64 = 5000;
/// Of those, the ones looked up in one round.
const LOOKS: i64 = 60;
/// A receipt whose money is still there after the time to open: how much longer it is kept, and how often looked up.
const LEFT: i64 = 365 * 86_400;
const LEFT_LOOK: i64 = 3600;
/// How long a question for one's own receipts is good, and the most one answer holds.
const ASKING: i64 = 600;
const PAGE: usize = 200;
/// How long someone who set out to pay is waited for.
const BUYING: i64 = 7 * 86_400;

/// A listing a receipt may be for.
struct Sold { chain: u64, seller: String, terms: Map<String, Value>, amount: String }
async fn sold(app: &App, r: &Receipt) -> Result<Vec<Sold>> {
    let Some(store) = app.shop.store() else { return Ok(vec![]) };
    let k = r.terms_hash.clone();
    let docs: Vec<(i64, String, Vec<u8>)> = store.read(move |c| -> Result<Vec<_>> { let mut s = c.prepare("SELECT chain,poster,document FROM postings WHERE key=?")?; let r = s.query_map([k], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?; Ok(r) }).await?;
    Ok(docs.into_iter().filter_map(|(chain, seller, doc)| {
        let d: Value = serde_json::from_slice(&doc).ok()?;
        let terms = listing::terms_block(d["terms"]["inline_md"].as_str()?).ok()?;
        let amount = terms.get("amount")?.as_str().filter(|a| num::is_dec(a))?.to_string();
        Some(Sold { chain: chain as u64, seller, terms, amount })
    }).filter(|s| !owners(app, &s.seller).is_empty()).collect())
}

/// What the chain says of an order's address.
pub async fn held(app: &App, chain: u64, at: &str, amount: &str) -> Result<Held> {
    let (rpc, usdc) = app.shop.net(chain).ok_or_else(|| anyhow!("chain {chain} is not read here"))?;
    let data = format!("0x70a08231{:0>64}", at.trim_start_matches("0x"));
    let (code, have) = tokio::join!(rpc.code(at), rpc.eth_call(usdc, &data));
    let there = !code?.is_empty();
    if there {
        let st = rpc.eth_call(at, &consts::selector("status()")).await?;
        let w = num::words(&st).filter(|w| w.len() >= 16).ok_or_else(|| anyhow!("a malformed status"))?;
        if let Some(h) = form::stands(&w) { return Ok(h) }
    }
    let have = num::words(&have?).and_then(|w| w.first().map(num::word_dec)).ok_or_else(|| anyhow!("a malformed balance"))?;
    Ok(match num::dec_cmp(&have, amount).is_lt() { false => Held::Paid, true if there && have == "0" => Held::Back, true => Held::Short(have) })
}

#[derive(Deserialize)]
pub struct Hand { receipt: String, /** From `buying`: who set out to pay. */ r#for: Option<String>, /** Where Eravon's web client was told to go back to; the same word stands in it. */ back: Option<String> }
/// Each order's address and how it stands. `told`: the seller has it. `unpaid`: the price is not
/// there yet, and with `kept` the seller is told when it is. `opened`: the receipt is not needed
/// any more. `refunded`: never opened, and the money is back. `late`: the time to open has passed
/// and there is money to take back. `lapsed`: it has passed and nothing was paid.
pub async fn hand_in(State(app): S, Maybe(me): Maybe, Extension(Visitor(ip)): Extension<Visitor>, Json(q): Json<Hand>) -> Api<Json<Value>> {
    limit(&app, &ip, "receipt", 12)?;
    let all = Some(q.receipt.trim()).filter(|t| t.len() <= 32 * 1024).and_then(form::read).ok_or_else(|| err::coded(400, "E_RECEIPT"))?;
    // The Eravon app comes back in whatever browser the system opens, where nobody may be signed in.
    let word = q.r#for.or_else(|| url::Url::parse(q.back.as_deref()?).ok()?.query_pairs().find(|(k, _)| k == "for").map(|(_, v)| v.into_owned()));
    let set_out = word.as_deref().and_then(|f| app.db.run(|c| c.query_row("SELECT account FROM buying WHERE token=? AND at>?", params![f, now() - BUYING], |r| r.get::<_, String>(0)).optional()).ok().flatten());
    let me = set_out.or(me);
    let mut out = vec![];
    for r in &all {
        for s in sold(&app, r).await? {
            let fit = || err::coded(400, "E_RECEIPT");
            let case = form::case_id(&s.terms, r).ok_or_else(fit)?;
            let at = index::order_address(consts::LOGIC, &case).ok_or_else(fit)?;
            if !r.sig.is_empty() && !r.signed(s.chain, &case) { return Err(fit()) }
            let t = now();
            let over = r.open_by as i64 <= t;
            let (mut got, mut kept) = (None, false);
            let state = match held(&app, s.chain, &at, &s.amount).await.map_err(|e| { tracing::warn!(chain = s.chain, "reading a paid order: {e:#}"); err::unread("the chain could not be read") })? {
                Held::Opened => { kept = true; "opened" }
                Held::Back => "refunded",
                Held::Paid if over => "late",
                Held::Short(b) if over => if b == "0" { "lapsed" } else { got = Some(b); "late" },
                // Unsigned, the buyer's consent is on the chain or nowhere: there the money has to come first.
                Held::Short(b) => { got = Some(b); kept = !r.sig.is_empty() && keep(&app, r, &s, &at, Some(&ip), t)?; "unpaid" }
                Held::Paid => { kept = keep(&app, r, &s, &at, None, t)?; "told" }
            };
            if let Some(a) = me.as_ref().filter(|a| state != "lapsed" && !sells(&app, a, &s.seller)) {
                app.db.run(|c| c.execute("INSERT OR IGNORE INTO purchases VALUES(?,?,?,?)", params![a, s.chain as i64, at, t]))?;
                if ["told", "opened"].contains(&state) { app.bus.me(a, "paid", json!({"chain": s.chain, "order": at, "terms": r.terms_hash})) }
            }
            out.push(json!({"chain": s.chain, "order": at, "state": state, "kept": kept, "got": got.map(|b| num::price(&b, consts::DECIMALS)), "title": title_of(&app, &r.terms_hash), "price": num::price(&s.amount, consts::DECIMALS)}));
        }
    }
    if out.is_empty() { return Err(err::coded(404, "E_NO_LISTING")) }
    Ok(Json(json!({"orders": out})))
}

/// A word for the way back from Eravon that says whose purchase it is, good for a week.
pub async fn buying(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    limit(&app, &a, "buying", 30)?;
    let token = crypto::hex_encode(&crypto::random::<16>()?);
    app.db.tx(|c| -> rusqlite::Result<()> { c.execute("DELETE FROM buying WHERE at<=?", [now() - BUYING])?; c.execute("INSERT INTO buying VALUES(?,?,?)", params![token, a, now()])?; Ok(()) })?;
    Ok(Json(json!({"for": token})))
}

/// The buyer in the table: a keyed hash, since the chain does not show the key yet.
pub fn tag(app: &App, buyer: &str) -> String {
    let mut b = crypto::derive(&app.cfg.secret_bytes().unwrap_or_default(), "nedavah receipts buyer v1").to_vec();
    b.extend(buyer.to_lowercase().as_bytes());
    crypto::hex_encode(&crypto::sha256(&b))
}

/// Keeps a receipt. `waits`: its money is not there yet, and the visitor it counts against; false
/// when there is no room for it.
fn keep(app: &Arc<App>, r: &Receipt, s: &Sold, at: &str, waits: Option<&str>, t: i64) -> Api<bool> {
    let sealed = app.shop.seal.seal(&s.seller, r.text.as_bytes())?;
    if let Some(ip) = waits {
        let (here, all): (bool, i64) = app.db.run(|c| Ok((c.query_row("SELECT EXISTS(SELECT 1 FROM receipts WHERE chain=? AND order_address=?)", params![s.chain as i64, at], |r| r.get(0))?, c.query_row("SELECT count(*) FROM receipts WHERE paid_at IS NULL AND open_by>?", [t], |r| r.get(0))?)))?;
        if !here && (all >= WAITING || !app.limits.take_day(ip, "receipts waiting", WAITING_A_DAY)) { return Ok(false) }
    }
    let prev = (!r.prev.trim_start_matches("0x").bytes().all(|b| b == b'0')).then_some(&r.prev);
    let was: Option<bool> = app.db.tx(|c| -> rusqlite::Result<_> {
        let was = c.query_row("SELECT paid_at IS NOT NULL FROM receipts WHERE chain=? AND order_address=?", params![s.chain as i64, at], |r| r.get(0)).optional()?;
        c.execute("INSERT INTO receipts(chain,order_address,terms,seller,box,nonce,prev,buyer,amount,open_by,at,paid_at,looked_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?11)
            ON CONFLICT(chain,order_address) DO UPDATE SET paid_at=coalesce(paid_at,excluded.paid_at)", params![s.chain as i64, at, r.terms_hash, s.seller, sealed.body, &sealed.nonce[..], prev, tag(app, &r.buyer_key), s.amount, r.open_by as i64, t, waits.is_none().then_some(t)])?;
        Ok(was)
    })?;
    if waits.is_none() && was != Some(true) { tell(app, s.chain as i64, &s.seller, &r.terms_hash, at) }
    Ok(true)
}
/// The pages that show this seller's shop and orders read them anew.
fn stir(app: &App, seller: &str) {
    for (root, _) in owners(app, seller) { app.bus.say(format!("shop:{root}"), "shop", json!({"root": root})) }
    app.bus.say("shop:all", "shop", json!({}));
}
/// The seller hears once that an order is paid.
fn tell(app: &App, chain: i64, seller: &str, terms: &str, at: &str) {
    let title = title_of(app, terms);
    for (root, a) in owners(app, seller) {
        app.bus.say(format!("shop:{root}"), "shop", json!({"root": root, "order": at}));
        for h in &a.here { notice(app, h, "order", json!({"title": title, "order": at, "chain": chain})) }
    }
}

/// The accounts this purchase is kept under hear that the money is there.
fn bought(app: &App, chain: i64, terms: &str, at: &str) {
    let v: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT account FROM purchases WHERE chain=? AND order_address=?")?; let r = s.query_map(params![chain, at], |r| r.get(0))?.collect(); r }).unwrap_or_default();
    for a in v { app.bus.me(&a, "paid", json!({"chain": chain, "order": at, "terms": terms})) }
}

/// How many of each listing are paid and may still be opened: chain and terms.
pub fn spoken(app: &App) -> HashMap<(u64, String), u64> {
    let v: Vec<(i64, String, String, String)> = app.db.run(|c| { let mut s = c.prepare("SELECT chain,order_address,terms,seller FROM receipts WHERE paid_at IS NOT NULL AND open_by>?")?; let r = s.query_map([now()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect(); r }).unwrap_or_default();
    let mut out = HashMap::new();
    for (chain, at, terms, seller) in v { if !app.shop.opened(chain as u64, &at) && !app.shop.taken_down(chain as u64, &seller, &terms) { *out.entry((chain as u64, terms)).or_default() += 1 } }
    out
}
/// Paid orders whose cases the seller has still to open, each with the receipt for its Eravon.
/// `down`: the listing was taken down since, so that it cannot be opened and the buyer takes the money back.
pub fn waiting(app: &App, sellers: &[String], open: &std::collections::BTreeSet<String>) -> Vec<Value> {
    let mut out = vec![];
    for s in sellers {
        let v: Vec<(i64, String, String, Vec<u8>, Vec<u8>, i64, i64, String)> = app.db.run(|c| { let mut q = c.prepare("SELECT chain,order_address,terms,box,nonce,paid_at,open_by,amount FROM receipts WHERE seller=? AND paid_at IS NOT NULL AND open_by>? ORDER BY paid_at LIMIT 200")?; let r = q.query_map(params![s, now()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?.collect(); r }).unwrap_or_default();
        for (chain, at, terms, b, n, t, by, amount) in v { if open.contains(&at) { continue } if let Ok(x) = app.shop.seal.open(s, &n, &b) { out.push(json!({"chain": chain, "order": at, "terms": terms, "title": title_of(app, &terms), "at": t, "openBy": by, "price": num::price(&amount, consts::DECIMALS), "buyer": form::read(&String::from_utf8_lossy(&x)).and_then(|l| l.into_iter().find(|r| r.terms_hash == terms).map(|r| r.buyer_key)), "down": app.shop.taken_down(chain as u64, s, &terms), "receipt": String::from_utf8_lossy(&x)})) } }
    }
    out
}

/// What is known of an order that is not open: its listing, its seller, the price, until when it may open.
pub struct Kept { pub terms: String, pub seller: String, pub amount: String, pub open_by: i64, pub at: i64, pub paid: bool }
pub fn kept(app: &App, chain: u64, at: &str) -> rusqlite::Result<Option<Kept>> {
    app.db.run(|c| c.query_row("SELECT terms,seller,amount,open_by,at,paid_at IS NOT NULL FROM receipts WHERE chain=? AND order_address=?", params![chain as i64, at], |r| Ok(Kept { terms: r.get(0)?, seller: r.get(1)?, amount: r.get(2)?, open_by: r.get(3)?, at: r.get(4)?, paid: r.get(5)? })).optional())
}
/// The order paid for under these terms and not open yet.
pub fn paid_for(app: &App, terms: &str) -> Option<(i64, String)> {
    app.db.run(|c| c.query_row("SELECT chain,order_address FROM receipts WHERE terms=? AND paid_at IS NOT NULL AND open_by>? ORDER BY paid_at DESC LIMIT 1", params![terms, now()], |r| Ok((r.get(0)?, r.get(1)?))).optional()).ok().flatten()
}
/// Orders this buyer has paid that follow `prev`: their addresses and terms.
pub fn after(app: &App, chain: u64, prev: &str, seller: &str, buyer: &str) -> Vec<(String, String)> {
    app.db.run(|c| { let mut s = c.prepare("SELECT order_address,terms FROM receipts WHERE prev=? AND chain=? AND seller=? AND buyer=? AND paid_at IS NOT NULL AND open_by>? LIMIT 5")?; let r = s.query_map(params![prev, chain as i64, seller, tag(app, buyer), now()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect(); r }).unwrap_or_default()
}
pub fn told(app: &App, at: &str) -> bool { app.db.run(|c| c.query_row("SELECT 1 FROM receipts WHERE order_address=? AND paid_at IS NOT NULL", [at], |_| Ok(())).optional()).ok().flatten().is_some() }

// ---------- a buyer's own, for the key alone

fn nonce(app: &App, a: &str, expires: i64) -> String {
    let mut b = crypto::derive(&app.cfg.secret_bytes().unwrap_or_default(), "nedavah receipts nonce v1").to_vec();
    b.extend(format!("{a} {expires}").as_bytes());
    crypto::hex_encode(&crypto::sha256(&b)[..16])
}
/// The five lines a buyer's key signs. The first keeps it apart from anything else a key signs.
fn text(app: &App, a: &str, nonce: &str, expires: i64) -> String {
    format!("eravon.receipts/1\nsite:{}\naddress:{a}\nnonce:{nonce}\nexpires:{expires}", app.cfg.host().split(':').next().unwrap_or_default())
}
#[derive(Deserialize)]
pub struct Ask { address: String }
/// Answered alike for every address: it does not say whether there are any.
pub async fn challenge(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Json(q): Json<Ask>) -> Api<Json<Value>> {
    limit(&app, &ip, "receipts asked", 60)?;
    let a = eth::parse_address(&q.address).ok_or_else(|| err::form("address"))?;
    let expires = now() + ASKING;
    Ok(Json(json!({"nonce": nonce(&app, &a, expires), "expires": expires})))
}
#[derive(Deserialize)]
pub struct Fetch { address: String, nonce: String, expires: i64, sig: String, after: Option<String> }
pub async fn fetch(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Json(q): Json<Fetch>) -> Api<Json<Value>> {
    limit(&app, &ip, "receipts asked", 60)?;
    let a = eth::parse_address(&q.address).ok_or_else(|| err::form("address"))?;
    let (t, no) = (now(), || err::form("the signature does not verify or has expired"));
    if q.expires <= t || q.expires > t + ASKING || !crypto::ct_eq(q.nonce.as_bytes(), nonce(&app, &a, q.expires).as_bytes()) { return Err(no()) }
    let by = eth::parse_signature(q.sig.trim()).and_then(|s| eth::recover_personal(&text(&app, &a, &q.nonce, q.expires), &s));
    if by.ok().as_deref() != Some(a.as_str()) { return Err(no()) }
    let from = match &q.after { None => (0, String::new()), Some(x) => x.split_once(':').and_then(|(c, o)| Some((c.parse::<i64>().ok()?, eth::parse_address(o)?))).ok_or_else(|| err::form("after"))? };
    type Line = (i64, String, String, Vec<u8>, Vec<u8>, String);
    let mut v: Vec<Line> = app.db.run(|c| { let mut s = c.prepare("SELECT chain,order_address,seller,nonce,box,CASE WHEN open_by<=?2 THEN 'late' WHEN paid_at IS NULL THEN 'unpaid' ELSE 'told' END FROM receipts WHERE buyer=?1 AND (open_by>?2 OR paid_at IS NOT NULL OR looked_at>open_by) AND (chain,order_address)>(?3,?4) ORDER BY chain,order_address LIMIT ?5")?; let r = s.query_map(params![tag(&app, &a), t, from.0, from.1, PAGE as i64 + 1], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect(); r })?;
    let more = v.len() > PAGE;
    v.truncate(PAGE);
    let next = v.last().filter(|_| more).map(|l| format!("{}:{}", l.0, l.1));
    let l = v.into_iter().map(|(chain, at, seller, n, b, state)| Ok(json!({"chain": chain, "order": at, "receipt": String::from_utf8_lossy(&app.shop.seal.open(&seller, &n, &b)?), "state": state}))).collect::<Result<Vec<_>>>()?;
    let mut out = json!({"receipts": l});
    if let Some(n) = next { out["more"] = json!(true); out["after"] = json!(n); }
    Ok(Json(out))
}

// ---------- the round

/// Tells the sellers whose money has arrived, and forgets what nobody needs any more.
pub async fn run(app: Arc<App>) {
    if app.shop.store().is_none() { return }
    let every = if app.cfg.sample { 2 } else { 20 };
    loop {
        tokio::time::sleep(Duration::from_secs(every)).await;
        if let Err(e) = sweep(&app).await { tracing::error!("receipts: {e:#}") }
    }
}
async fn sweep(app: &Arc<App>) -> Result<()> {
    let t = now();
    type Row = (i64, String, String, String, String, i64, bool);
    // One that waits is looked up the more rarely the longer it has: after a tenth of its age, every ten minutes at the least.
    let rows: Vec<Row> = app.db.run(|c| {
        c.execute("DELETE FROM receipts WHERE open_by<=?", [t - LEFT])?;
        let mut s = c.prepare("SELECT chain,order_address,terms,seller,amount,paid_at,1 FROM receipts WHERE paid_at IS NOT NULL AND open_by>?1
            UNION ALL SELECT * FROM (SELECT chain,order_address,terms,seller,amount,at,0 FROM receipts WHERE paid_at IS NULL AND open_by>?1 AND looked_at<=?1-min((?1-at)/10,600) ORDER BY looked_at LIMIT ?2)")?;
        let r = s.query_map([t, LOOKS], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect(); r
    })?;
    for (chain, at, terms, seller, amount, since, paid) in rows {
        let drop = || app.db.run(|c| c.execute("DELETE FROM receipts WHERE chain=? AND order_address=?", params![chain, at]));
        match held(app, chain as u64, &at, &amount).await {
            Ok(Held::Back) => { drop()?; stir(app, &seller); }
            // Not before the site has the order itself: a price for one buyer is payable again when neither says it is paid.
            Ok(Held::Opened) => if app.shop.opened(chain as u64, &at) { drop()?; },
            Ok(Held::Paid) => if !paid && app.db.run(|c| c.execute("UPDATE receipts SET paid_at=?3 WHERE chain=?1 AND order_address=?2 AND paid_at IS NULL", params![chain, at, t]))? == 1 { tell(app, chain, &seller, &terms, &at); bought(app, chain, &terms, &at); app.bus.say("shop:all", "shop", json!({})); },
            Ok(Held::Short(_)) if paid => if t - since >= FRESH { app.db.run(|c| c.execute("UPDATE receipts SET paid_at=NULL, looked_at=?3 WHERE chain=?1 AND order_address=?2", params![chain, at, t]))?; },
            Ok(Held::Short(_)) => { app.db.run(|c| c.execute("UPDATE receipts SET looked_at=?3 WHERE chain=?1 AND order_address=?2", params![chain, at, t]))?; }
            Err(e) => tracing::debug!(chain, "reading a paid order: {e:#}"),
        }
    }
    // Past the time to open: what has money at its address stays for the buyer, the rest goes. Not in
    // the first minutes, when a node may be behind the last payment.
    let left: Vec<(i64, String)> = app.db.run(|c| { let mut s = c.prepare("SELECT chain,order_address FROM receipts WHERE open_by<=?1 AND (looked_at<=open_by OR looked_at<=?2) ORDER BY looked_at LIMIT ?3")?; let r = s.query_map([t - FRESH, t - LEFT_LOOK, LOOKS], |r| Ok((r.get(0)?, r.get(1)?)))?.collect(); r })?;
    for (chain, at) in left {
        // Any money at all: the least there can be stands in for the price.
        match held(app, chain as u64, &at, "1").await {
            Ok(Held::Paid) => { app.db.run(|c| c.execute("UPDATE receipts SET looked_at=?3 WHERE chain=?1 AND order_address=?2", params![chain, at, t]))?; }
            Ok(_) => { app.db.run(|c| c.execute("DELETE FROM receipts WHERE chain=? AND order_address=?", params![chain, at]))?; }
            Err(e) => tracing::debug!(chain, "reading an order past its time: {e:#}"),
        }
    }
    Ok(())
}
