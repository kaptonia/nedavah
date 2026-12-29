//! Monthly support. The reader signs once; a contract without an owner moves the agreed amount
//! from the reader's wallet to the author's, at most once a month (contracts/src/Monthly.sol).
//! This site holds the key that may trigger it, and so decides one thing: whether a month is
//! taken. It looks at what the contract cannot see: whether the author still has that address
//! and is still verified, and whether the author has said that this month is enough.
use crate::accounts::notice;
use crate::db::now;
use crate::error::{self as err, Api, ApiError};
use crate::resolve::clean;
use crate::web::{limit, Me, S};
use crate::{bindings, identity, projects, support, works, App, ChainCtx};
use akhuzan_market::crypto::{hex_decode, hex_encode};
use akhuzan_market::eth::{address_bytes, keccak256, key_address, parse_address};
use anyhow::{anyhow, bail, Result};
use axum::extract::{Path, Query, State};
use axum::Json;
use k256::ecdsa::SigningKey;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

/// Below this the site's own fee for moving the money would be out of proportion.
const LEAST: u128 = 1_000_000;
/// The site pays the network for every charge; when that is dear, the charge waits.
const DEAREST: u128 = 300_000_000_000_000;
/// Days a month's payment is tried for when the wallet is short.
const TRIES: i64 = 5;
/// The latest day of a month a payment falls due, so that the tries stay inside the month.
const LAST_DAY: i64 = 24;

/// The key that triggers. It can take nothing for itself: the worst it can do is not to stop.
pub struct Trigger { key: SigningKey, pub address: String, gate: tokio::sync::Mutex<()> }
impl Trigger {
    pub fn load(path: &std::path::Path) -> Result<Trigger> {
        let t = std::fs::read_to_string(path)?;
        let key = SigningKey::from_slice(&hex_decode(t.trim().trim_start_matches("0x")).ok_or_else(|| anyhow!("trigger key: 64 hex digits"))?)?;
        Ok(Trigger { address: key_address(key.verifying_key()), key, gate: Default::default() })
    }
}

// ---------- the calendar, as the contract has it

/// Year, month from 0, day from 1.
fn civil(t: i64) -> (i64, i64, i64) {
    let z = t.div_euclid(86400) + 719468;
    let (era, doe) = (z.div_euclid(146097), z.rem_euclid(146097));
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = (mp + 2) % 12;
    (yoe + era * 400 + i64::from(m < 2), m, doy - (153 * mp + 2) / 5 + 1)
}
pub fn month_of(t: i64) -> i64 { let (y, m, _) = civil(t); y * 12 + m }
fn start_of(month: i64) -> i64 {
    let (y, m) = (month.div_euclid(12), month.rem_euclid(12));
    let y = if m < 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * ((m + 10) % 12) + 2) / 5;
    (era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468) * 86400
}
/// When a month's payment falls due: the day the reader began on, at the same time of day.
fn due(began: i64, month: i64) -> i64 { let (_, _, d) = civil(began); start_of(month) + (d.min(LAST_DAY) - 1) * 86400 + began.rem_euclid(86400) }

// ---------- talking to the contract

fn word(n: u128) -> String { format!("{n:064x}") }
fn pad(a: &str) -> String { format!("{:0>64}", a.trim_start_matches("0x").to_lowercase()) }
fn call(sig: &str) -> String { format!("0x{}", hex_encode(&keccak256(sig.as_bytes())[..4])) }
fn tail(b: &[u8]) -> String { let mut h = hex_encode(b); while !h.len().is_multiple_of(64) { h.push('0') } format!("{}{h}", word(b.len() as u128)) }
fn num(h: &str) -> u128 { let t = h.trim_start_matches("0x").trim_start_matches('0'); if t.len() > 32 { u128::MAX } else { u128::from_str_radix(t, 16).unwrap_or(0) } }
fn text(h: &str) -> Option<String> { let b = hex_decode(h.trim_start_matches("0x"))?; let n = usize::from_str_radix(&hex_encode(b.get(32..64)?), 16).ok()?; String::from_utf8(b.get(64..64usize.checked_add(n)?)?.to_vec()).ok() }

#[derive(Debug, Clone)]
struct Terms { payer: String, to: String, amount: u128, months: i64, trigger: String, salt: String, deadline: i64 }
impl Terms {
    fn words(&self) -> String { format!("{}{}{}{}{}{}{}", pad(&self.payer), pad(&self.to), word(self.amount), word(self.months as u128), pad(&self.trigger), pad(&self.salt), word(self.deadline as u128)) }
    fn id(&self) -> String {
        let t = keccak256(b"Terms(address payer,address to,uint96 amount,uint8 months,address trigger,uint256 salt,uint256 deadline)");
        format!("0x{}", hex_encode(&keccak256(&hex_decode(&format!("{}{}", hex_encode(&t), self.words())).unwrap_or_default())))
    }
    fn open(&self, sig: &[u8]) -> String { format!("{}{}{}{}", call("open((address,address,uint96,uint8,address,uint256,uint256),bytes)"), self.words(), word(256), tail(sig)) }
}
/// `end` is 0 when the reader has ended it, `payer` empty when there is no such plan.
struct Plan { payer: bool, end: i64 }
async fn plan(c: &ChainCtx, at: &str, id: &str) -> Result<Plan> {
    let h = c.rpc.eth_call(at, &format!("{}{}", call("plans(bytes32)"), pad(id))).await?;
    let b = h.trim_start_matches("0x");
    if b.len() != 384 { bail!("not the contract") }
    Ok(Plan { payer: num(&b[..64]) != 0, end: num(&b[256..320]) as i64 })
}

fn rlp_num(n: u128) -> Vec<u8> { let b = n.to_be_bytes(); let i = b.iter().position(|x| *x != 0).unwrap_or(16); rlp(&b[i..]) }
fn rlp(b: &[u8]) -> Vec<u8> { if b.len() == 1 && b[0] < 128 { b.to_vec() } else { let mut o = head(b.len(), 128); o.extend(b); o } }
fn head(n: usize, o: u8) -> Vec<u8> { if n < 56 { vec![o + n as u8] } else { let b = (n as u64).to_be_bytes(); let i = b.iter().position(|x| *x != 0).unwrap_or(7); let mut v = vec![o + 55 + (8 - i) as u8]; v.extend(&b[i..]); v } }
fn list(v: &[Vec<u8>]) -> Vec<u8> { let b = v.concat(); let mut o = head(b.len(), 192); o.extend(b); o }

#[derive(Debug)]
enum Unsent { /// The chain says this would fail.
    Refused(String), Other(anyhow::Error) }
impl From<anyhow::Error> for Unsent { fn from(e: anyhow::Error) -> Unsent { Unsent::Other(e) } }

/// Sends one transaction with the trigger's key and gives its hash.
async fn send(app: &App, c: &ChainCtx, to: &str, data: &str) -> Result<String, Unsent> {
    let k = app.trigger.as_ref().ok_or_else(|| anyhow!("no trigger key"))?;
    let _one = k.gate.lock().await;
    let gas = match c.rpc.call_once("eth_estimateGas", json!([{"from": k.address, "to": to, "data": data}])).await { Ok(g) => num(g.as_str().unwrap_or("")) * 13 / 10, Err(e) => { let t = format!("{e:#}"); return Err(if t.contains("revert") { Unsent::Refused(t) } else { Unsent::Other(e) }) } };
    let b = c.rpc.call("eth_getBlockByNumber", json!(["latest", false])).await?;
    let tip = c.rpc.call("eth_maxPriorityFeePerGas", json!([])).await.ok().map(|t| num(t.as_str().unwrap_or(""))).unwrap_or(1_000_000);
    let most = num(b["baseFeePerGas"].as_str().unwrap_or("")) * 2 + tip;
    if gas * most > DEAREST && !app.cfg.sample { return Err(anyhow!("the network is dear now").into()) }
    let nonce = num(c.rpc.call("eth_getTransactionCount", json!([k.address, "pending"])).await?.as_str().unwrap_or(""));
    let mut f = vec![rlp_num(c.cfg.id as u128), rlp_num(nonce), rlp_num(tip), rlp_num(most), rlp_num(gas), rlp(&address_bytes(to).ok_or_else(|| anyhow!("address"))?), rlp_num(0), rlp(&hex_decode(data.trim_start_matches("0x")).ok_or_else(|| anyhow!("data"))?), vec![0xc0]];
    let mut raw = vec![2u8]; raw.extend(list(&f));
    let (s, v) = k.key.sign_prehash_recoverable(&keccak256(&raw));
    let (r, s) = (s.r().to_bytes(), s.s().to_bytes());
    let strip = |b: &[u8]| rlp(&b[b.iter().position(|x| *x != 0).unwrap_or(32)..]);
    f.extend([rlp_num(v.to_byte() as u128), strip(&r), strip(&s)]);
    let mut raw = vec![2u8]; raw.extend(list(&f));
    let h = c.rpc.call_once("eth_sendRawTransaction", json!([format!("0x{}", hex_encode(&raw))])).await?;
    h.as_str().map(str::to_string).ok_or_else(|| anyhow!("no hash").into())
}
/// Some(true) done, Some(false) failed, None not in a block yet.
async fn outcome(c: &ChainCtx, tx: &str) -> Option<bool> { let r = c.rpc.call("eth_getTransactionReceipt", json!([tx])).await.ok()?; if r.is_null() { None } else { Some(r["status"] == "0x1") } }
async fn settled(c: &ChainCtx, tx: &str, secs: u64) -> Option<bool> { for _ in 0..secs { if let Some(x) = outcome(c, tx).await { return Some(x) } tokio::time::sleep(Duration::from_secs(1)).await; } None }

// ---------- what is kept

/// `opening` sent, `active`, `stopped` the site takes no more though the plan may stand on chain,
/// `cancelled` ended on chain, `ended` ran its months, `failed` never opened.
struct Sub { id: String, chain: u64, root: String, payer: String, to: String, amount: String, account: String, work: Option<String>, name: String, words: String, seen: String, project: Option<String>, state: String, reason: Option<String>, began: i64, end: i64, last: i64, next: i64, tries: i64, tx: String }
const COLS: &str = "id,chain,root,payer,to_address,amount,account,work,name,words,state,reason,began,end_month,last_month,next_at,tries,tx,seen,project";
fn row(r: &rusqlite::Row) -> rusqlite::Result<Sub> { Ok(Sub { id: r.get(0)?, chain: r.get::<_, i64>(1)? as u64, root: r.get(2)?, payer: r.get(3)?, to: r.get(4)?, amount: r.get(5)?, account: r.get(6)?, work: r.get(7)?, name: r.get(8)?, words: r.get(9)?, state: r.get(10)?, reason: r.get(11)?, began: r.get(12)?, end: r.get(13)?, last: r.get(14)?, next: r.get(15)?, tries: r.get(16)?, tx: r.get(17)?, seen: r.get(18)?, project: r.get(19)? }) }
fn get(app: &App, wh: &str, p: impl rusqlite::Params) -> Vec<Sub> { app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM subs WHERE {wh}"))?; let r = s.query_map(p, row)?.collect(); r }).unwrap_or_default() }
fn put(app: &App, s: &Sub, state: &str, reason: Option<&str>) {
    let _ = app.db.run(|c| c.execute("UPDATE subs SET state=?, reason=? WHERE id=?", params![state, reason, s.id]));
    app.bus.me(&s.account, "sub", json!({"id": s.id, "root": s.root}));
}
fn say(app: &App, s: &Sub, what: &str) { notice(app, &s.account, "sub", json!({"root": s.root, "name": s.project.as_deref().and_then(|p| projects::title(app, p)).or_else(|| identity::kept(app, &s.root).and_then(|a| a.0.name)), "state": what, "amount": s.amount})) }
/// A project that is done takes no more: its subscriptions stop at once.
pub fn closed(app: &App, project: &str) { for s in get(app, "project=? AND state IN ('active','opening')", [project]) { put(app, &s, "stopped", Some("closed")); say(app, &s, "closed") } }
fn paid(s: &Sub) -> support::Paid<'_> { support::Paid { plan: &s.id, chain: s.chain, root: &s.root, payer: &s.payer, to: &s.to, work: s.work.as_deref(), project: s.project.as_deref(), account: &s.account, name: &s.name, words: &s.words, seen: &s.seen } }
fn took(app: &App, s: &Sub, month: i64, tx: &str) { let _ = app.db.run(|c| c.execute("INSERT OR IGNORE INTO charges VALUES(?,?,?)", params![s.id, month, tx])); }

// ---------- what an author asks, and who has subscribed to whom

/// A price: at least what makes a monthly charge worth its fee on the chain, which this site pays.
pub fn priced(v: Option<String>) -> Api<Option<String>> { v.map(|v| v.parse::<u128>().ok().filter(|v| (LEAST..=1_000_000_000_000).contains(v)).map(|v| v.to_string()).ok_or_else(|| err::form("price"))).transpose() }
pub fn price(app: &App, root: &str) -> Option<String> { app.db.run(|c| c.query_row("SELECT amount FROM prices WHERE root=?", [root], |r| r.get(0)).optional()).ok().flatten() }
#[derive(Deserialize)]
pub struct Price { amount: Option<String> }
/// It binds whoever subscribes from now on; who has subscribed already pays what they signed.
pub async fn set_price(State(app): S, Me(a): Me, Path(root): Path<String>, Json(q): Json<Price>) -> Api<Json<Value>> {
    let root = root.to_lowercase();
    if identity::root_of(&app, &a).as_deref() != Some(&root) { return Err(err::forbidden("not the author")) }
    let p = priced(q.amount)?;
    app.db.run(|c| match &p { Some(p) => c.execute("INSERT OR REPLACE INTO prices VALUES(?,?,?)", params![root, p, now()]), None => c.execute("DELETE FROM prices WHERE root=?", [&root]) })?;
    app.bus.say(format!("author:{root}"), "author", json!({"root": root}));
    Ok(Json(json!({"price": p})))
}
/// Authors and projects this account has subscribed to. One that has ended stays until the month
/// that was paid for is over.
pub fn held(app: &App, a: &str) -> Vec<(String, Option<String>)> {
    app.db.run(|c| { let mut s = c.prepare("SELECT root,project FROM subs WHERE account=?1 AND (state='active' OR state NOT IN ('failed','opening') AND last_month>=?2) GROUP BY root,project ORDER BY min(began)")?; let r = s.query_map(params![a, month_of(now())], |r| Ok((r.get(0)?, r.get(1)?)))?.collect(); r }).unwrap_or_default()
}
/// Whether one of the two has subscribed to the other. Who subscribed without telling the author
/// their name is left out, or this would tell it.
pub fn tied(app: &App, a: &str, b: &str) -> bool {
    [(a, b), (b, a)].iter().any(|(x, y)| identity::root_of(app, y).is_some_and(|r| app.db.run(|c| c.query_row("SELECT 1 FROM subs WHERE account=? AND root=? AND state='active' AND name<>'' LIMIT 1", [x, &r.as_str()], |_| Ok(())).optional()).ok().flatten().is_some()))
}

// ---------- beginning

fn contract(app: &App, chain: u64) -> Api<(&ChainCtx, &str, &Trigger)> {
    let c = app.chain(chain).ok_or_else(|| err::form("chain"))?;
    Ok((c, c.cfg.monthly.as_deref().ok_or_else(|| err::missing("monthly support on this chain"))?, app.trigger.as_ref().ok_or_else(|| err::missing("monthly support"))?))
}
#[derive(Deserialize)]
pub struct Ask { chain: u64, payer: String }
/// What a wallet needs to know to sign: how much is still promised to other authors out of the
/// same allowance, and how the coin names itself.
pub async fn before(State(app): S, Me(_): Me, Query(q): Query<Ask>) -> Api<Json<Value>> {
    let (c, at, _) = contract(&app, q.chain)?;
    let p = parse_address(&q.payer).ok_or_else(|| err::form("payer"))?;
    let u = &c.cfg.usdc;
    let ask = |d: String| async move { c.rpc.eth_call(u, &d).await.map_err(|e| err::unread(e.to_string())) };
    let (n, name, version, allowed) = tokio::try_join!(ask(format!("{}{}", call("nonces(address)"), pad(&p))), ask(call("name()")), ask(call("version()")), ask(format!("{}{}{}", call("allowance(address,address)"), pad(&p), pad(at))))?;
    Ok(Json(json!({"now": now(), "nonce": num(&n).to_string(), "name": text(&name), "version": text(&version), "allowed": num(&allowed).to_string(), "owed": owed(&app, q.chain, &p).to_string()})))
}
fn owed(app: &App, chain: u64, payer: &str) -> u128 {
    let m = month_of(now());
    get(app, "chain=? AND payer=? AND state IN ('active','opening')", params![chain as i64, payer]).iter().map(|s| s.amount.parse::<u128>().unwrap_or(0) * (s.end - s.last.max(m - 1)).max(0) as u128).sum()
}
#[derive(Deserialize)]
pub struct Begin { root: String, #[serde(default)] work: Option<String>, #[serde(default)] project: Option<String>, chain: u64, payer: String, amount: String, months: i64, salt: String, deadline: i64, signature: String, permit: Option<Permit>, #[serde(default)] name: String, #[serde(default)] words: String, #[serde(default)] quiet: bool }
#[derive(Deserialize)]
pub struct Permit { value: String, deadline: i64, signature: String }
/// A wallet writes the last byte as 0 or 1, or 27 or 28; the contracts take the latter.
fn sig(h: &str) -> Api<Vec<u8>> { let mut b = hex_decode(h.trim_start_matches("0x")).filter(|b| !b.is_empty() && b.len() < 4000).ok_or_else(|| err::form("signature"))?; if b.len() == 65 && b[64] < 27 { b[64] += 27 } Ok(b) }

pub async fn begin(State(app): S, Me(a): Me, Json(q): Json<Begin>) -> Api<Json<Value>> {
    limit(&app, &a, "monthly", 6)?;
    let (c, at, k) = contract(&app, q.chain)?;
    let root = q.root.to_lowercase();
    let payer = parse_address(&q.payer).ok_or_else(|| err::form("payer"))?;
    let amount: u128 = q.amount.parse().map_err(|_| err::form("amount"))?;
    if !(LEAST..=1_000_000_000_000).contains(&amount) || !(1..=12).contains(&q.months) { return Err(err::form("amount")) }
    let salt = q.salt.trim_start_matches("0x").to_lowercase();
    if salt.len() != 64 || hex_decode(&salt).is_none() || q.deadline < now() || q.deadline > now() + 7200 { return Err(err::form("terms")) }
    let author = match support::payable(&app, &root, q.work.as_deref(), q.project.as_deref()).await? { Ok((a, _)) => a, Err(v) => return Err(ApiError::new(409, "E_NOT_NOW", v["no"].as_str().unwrap_or(""))) };
    let asked = match q.project.as_deref() { Some(p) => projects::load(&app, p).and_then(|p| p.price), None => price(&app, &root) }.ok_or_else(|| err::coded(409, "E_NO_PRICE"))?;
    if asked != amount.to_string() { return Err(err::coded(409, "E_PRICE")) }
    let to = author.payout.as_ref().map(|p| p.address.clone()).ok_or_else(|| err::missing("address"))?;
    if to == payer { return Err(err::form("yourself")) }
    if !get(&app, "root=? AND payer=? AND project IS ? AND state IN ('active','opening')", params![root, payer, q.project]).is_empty() { return Err(err::coded(409, "E_SUBSCRIBED")) }
    let t = Terms { payer: payer.clone(), to: to.clone(), amount, months: q.months, trigger: k.address.clone(), salt, deadline: q.deadline };
    let open = t.open(&sig(&q.signature)?);
    let read = |d: String| async move { c.rpc.eth_call(&c.cfg.usdc, &d).await.map(|h| num(&h)).map_err(|e| err::unread(e.to_string())) };
    if read(format!("{}{}", call("balanceOf(address)"), pad(&payer))).await? < amount { return Err(err::coded(422, "E_SHORT")) }
    let sent = |e: Unsent, code: &'static str| match e { Unsent::Refused(w) => { tracing::info!("monthly: {w}"); err::coded(422, code) } Unsent::Other(e) => { tracing::warn!("monthly: {e:#}"); err::unread("the chain") } };
    if let Some(p) = &q.permit {
        let (v, s): (u128, _) = (p.value.parse().map_err(|_| err::form("permit"))?, sig(&p.signature)?);
        let base = format!("{}{}{}{}", pad(&payer), pad(at), word(v), word(p.deadline.max(0) as u128));
        let d = if s.len() == 65 { format!("{}{base}{}{}", call("permit(address,address,uint256,uint256,uint8,bytes32,bytes32)"), word(s[64] as u128), hex_encode(&s[..64])) } else { format!("{}{base}{}{}", call("permit(address,address,uint256,uint256,bytes)"), word(160), tail(&s)) };
        let tx = send(&app, c, &c.cfg.usdc, &d).await.map_err(|e| sent(e, "E_SIGNATURE"))?;
        if settled(c, &tx, 60).await != Some(true) { return Err(err::unread("the permission did not land")) }
    }
    if read(format!("{}{}{}", call("allowance(address,address)"), pad(&payer), pad(at))).await? < amount { return Err(err::coded(422, "E_ALLOWANCE")) }
    let tx = send(&app, c, at, &open).await.map_err(|e| sent(e, "E_SIGNATURE"))?;
    let (n, id) = (now(), t.id());
    let m = month_of(n);
    let work = q.work.filter(|_| q.project.is_none()).filter(|w| works::author_of(&app, w).as_deref() == Some(&root));
    app.db.run(|d| d.execute("INSERT INTO subs(id,chain,root,payer,to_address,amount,account,work,name,words,state,began,end_month,last_month,next_at,tries,tx,seen,project) VALUES(?,?,?,?,?,?,?,?,?,?,'opening',?,?,?,?,0,?,?,?)",
        params![id, q.chain as i64, root, payer, to, amount.to_string(), a, work, clean(&q.name, 30), clean(&q.words, 140), n, m + q.months - 1, m, due(n, m + 1), tx, support::seen(q.quiet), q.project]))?;
    let (x, i) = (app.clone(), id.clone());
    tokio::spawn(async move { for _ in 0..45 { tokio::time::sleep(Duration::from_secs(2)).await; if let Some(s) = get(&x, "id=? AND state='opening'", [&i]).first() { opened(&x, s).await } else { break } } });
    Ok(Json(json!({"id": id, "tx": tx})))
}
/// Looks whether a plan that was sent has landed.
async fn opened(app: &Arc<App>, s: &Sub) {
    let Some(c) = app.chain(s.chain) else { return };
    let Some(at) = c.cfg.monthly.as_deref() else { return };
    match outcome(c, &s.tx).await {
        Some(true) => {
            // The project may have closed while the plan was on its way.
            if s.project.as_deref().is_some_and(|p| projects::load(app, p).is_none_or(|p| !p.open || p.hidden.is_some())) { put(app, s, "stopped", Some("closed")) } else { put(app, s, "active", None) }
            took(app, s, s.last, &s.tx);
            for h in identity::kept(app, &s.root).map(|a| a.0.here).unwrap_or_default() { notice(app, &h, "subscribed", json!({"name": s.name, "words": s.words, "amount": s.amount, "project": s.project, "from": (!s.name.is_empty()).then_some(&s.account)})) }
            support::from_plan(app, paid(s), &s.tx, true).await;
            app.bus.say(format!("author:{}", s.root), "author", json!({"root": s.root}));
        }
        Some(false) => put(app, s, "failed", None),
        // Nothing for an hour: gone from the network, unless the plan is there after all.
        None if now() - s.began > 3600 => match plan(c, at, &s.id).await { Ok(p) if p.payer => put(app, s, "active", None), Ok(_) => put(app, s, "failed", None), Err(_) => {} },
        None => {}
    }
}

// ---------- each month

pub async fn run(app: Arc<App>) {
    if app.trigger.is_none() { return }
    loop {
        tokio::time::sleep(Duration::from_secs(if app.cfg.sample { 2 } else { 30 })).await;
        for s in get(&app, "state='opening'", []) { opened(&app, &s).await }
        for s in get(&app, "state='active' AND next_at<=? ORDER BY next_at LIMIT 100", [now()]) { if let Err(e) = month(&app, &s).await { tracing::warn!("monthly {}: {e:#}", s.id); later(&app, &s, now() + if app.cfg.sample { 10 } else { 1800 }, s.reason.as_deref(), s.tries) } }
    }
}
fn later(app: &App, s: &Sub, at: i64, reason: Option<&str>, tries: i64) {
    let _ = app.db.run(|c| c.execute("UPDATE subs SET next_at=?, reason=?, tries=? WHERE id=?", params![at, reason, tries, s.id]));
    app.bus.me(&s.account, "sub", json!({"id": s.id, "root": s.root}));
}
/// One payment that has fallen due: every question the contract cannot ask, then the charge.
async fn month(app: &Arc<App>, s: &Sub) -> Result<()> {
    let (c, at, _) = contract(app, s.chain).map_err(|e| anyhow!("{}", e.message))?;
    let m = month_of(now());
    if m > s.end { put(app, s, "ended", None); say(app, s, "ended"); return Ok(()) }
    let next = |reason: Option<&str>| later(app, s, due(s.began, m + 1), reason, 0);
    if m <= s.last { next(None); return Ok(()) }
    if plan(c, at, &s.id).await?.end == 0 { put(app, s, "cancelled", None); return Ok(()) }
    let a = identity::lately(app, &s.root, 60, 600).await?;
    if a.moved.is_some() || a.payout.as_ref().map(|p| p.address.as_str()) != Some(&s.to) { put(app, s, "stopped", Some("moved")); say(app, s, "moved"); return Ok(()) }
    if s.project.as_deref().is_some_and(|p| projects::load(app, p).is_none_or(|p| !p.open || p.hidden.is_some())) { put(app, s, "stopped", Some("closed")); say(app, s, "closed"); return Ok(()) }
    if s.project.is_none() && support::is_enough(app, &s.root) { next(Some("enough")); return Ok(()) }
    // A marker may be back tomorrow; a month in which it is not is let go.
    let tomorrow = |reason: &str| if month_of(now() + 86400) == m && s.tries + 1 < TRIES { later(app, s, now() + 86400, Some(reason), s.tries + 1); true } else { false };
    for b in bindings::of_root(app, &s.root).iter().filter(|b| b.state == "ok" && b.checked.is_none_or(|t| now() - t > 86400)) { bindings::check(app, &a, b).await; }
    if !bindings::of_root(app, &s.root).iter().any(|b| b.state == "ok") { if !tomorrow("unverified") { next(Some("unverified")) } return Ok(()) }
    let amount: u128 = s.amount.parse()?;
    let read = |d: String| async move { c.rpc.eth_call(&c.cfg.usdc, &d).await.map(|h| num(&h)) };
    let (has, may) = tokio::try_join!(read(format!("{}{}", call("balanceOf(address)"), pad(&s.payer))), read(format!("{}{}{}", call("allowance(address,address)"), pad(&s.payer), pad(at))))?;
    if has < amount || may < amount {
        let why = if may < amount { "revoked" } else { "short" };
        if s.tries == 0 { say(app, s, why) }
        // Five days in vain end it. When the month runs out first, only this month is let go.
        if !tomorrow(why) { if s.tries + 1 >= TRIES { put(app, s, "stopped", Some(why)); say(app, s, "stopped") } else { next(Some(why)) } }
        return Ok(())
    }
    let tx = match send(app, c, at, &format!("{}{}", call("charge(bytes32)"), pad(&s.id))).await { Ok(t) => t, Err(Unsent::Refused(w)) => bail!("refused: {w}"), Err(Unsent::Other(e)) => return Err(e) };
    match settled(c, &tx, 90).await {
        Some(true) => { app.db.run(|d| d.execute("UPDATE subs SET last_month=?, tx=? WHERE id=?", params![m, tx, s.id]))?; took(app, s, m, &tx); support::from_plan(app, paid(s), &tx, false).await; if m >= s.end { put(app, s, "ended", None); say(app, s, "ended") } else { next(None) } Ok(()) }
        // Not seen yet: the contract takes a month once, so asking again later does no harm.
        x => bail!("charge {tx}: {x:?}"),
    }
}

// ---------- the reader's own list

pub async fn mine(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    let v: Vec<Value> = get(&app, "account=? AND state<>'failed' ORDER BY state IN ('active','opening') DESC, began DESC LIMIT 200", [&a]).iter().map(|s| json!({"id": s.id, "chain": s.chain, "root": s.root, "name": identity::kept(&app, &s.root).and_then(|x| x.0.name), "author": works::face_of(&app, &s.root), "amount": s.amount, "payer": s.payer, "state": s.state, "reason": s.reason, "began": s.began, "next": (s.state == "active").then_some(s.next), "left": (s.end - s.last).max(0), "tx": s.tx, "project": s.project.as_deref().and_then(|p| projects::brief_of(&app, p))})).collect();
    Ok(Json(json!({"subs": v})))
}
fn own(app: &App, a: &str, id: &str) -> Api<Sub> { get(app, "id=? AND account=?", [id, a]).into_iter().next().ok_or_else(|| err::missing("subscription")) }
/// Ends it here at once: from now on the site triggers nothing. The plan itself is ended on the
/// chain by the reader's signature.
pub async fn stop(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let s = own(&app, &a, &id)?;
    if ["active", "opening"].contains(&s.state.as_str()) { put(&app, &s, "stopped", Some("reader")); app.bus.say(format!("author:{}", s.root), "author", json!({"root": s.root})) }
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct End { signature: String }
pub async fn cancel(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<End>) -> Api<Json<Value>> {
    limit(&app, &a, "monthly", 6)?;
    let s = own(&app, &a, &id)?;
    let (c, at, _) = contract(&app, s.chain)?;
    let d = format!("{}{}{}{}", call("cancel(bytes32,bytes)"), pad(&s.id), word(64), tail(&sig(&q.signature)?));
    let tx = send(&app, c, at, &d).await.map_err(|e| match e { Unsent::Refused(_) => err::coded(422, "E_SIGNATURE"), Unsent::Other(e) => { tracing::warn!("monthly: {e:#}"); err::unread("the chain") } })?;
    if settled(c, &tx, 60).await != Some(true) { return Err(err::unread("not in a block yet")) }
    put(&app, &s, "cancelled", None);
    Ok(Json(json!({"tx": tx})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar() {
        for d in 0..80_000i64 { let t = d * 86400 + 3600; let (y, m, day) = civil(t); assert!((0..12).contains(&m) && (1..=31).contains(&day)); let s = start_of(y * 12 + m); assert_eq!(civil(s), (y, m, 1)); assert_eq!(s + (day - 1) * 86400 + 3600, t); }
        assert_eq!(month_of(1_798_434_000), 2026 * 12 + 11);
        let b = 1_798_434_000; // 28 December
        assert_eq!(civil(due(b, 2027 * 12)), (2027, 0, 24));
        // Tried on five days, a payment stays in its month, and the next is at least 21 days on.
        for k in 0..24 { let (x, y) = (due(b, 2027 * 12 + k), due(b, 2027 * 12 + k + 1)); assert_eq!(month_of(x), month_of(x + (TRIES - 1) * 86400)); assert!(y - (x + (TRIES - 1) * 86400) >= 21 * 86400); }
    }
    #[test]
    fn numbers_on_the_wire() {
        assert_eq!(rlp_num(0), vec![0x80]); assert_eq!(rlp_num(127), vec![127]); assert_eq!(rlp_num(1024), vec![0x82, 4, 0]);
        assert_eq!(rlp(&[7u8; 60])[..2], [0xb8, 60]); assert_eq!(list(&[vec![0x80]]), vec![0xc1, 0x80]);
    }
}
