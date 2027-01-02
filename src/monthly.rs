//! Monthly support. The reader opens a plan with the contract and pays the first month
//! (contracts/src/Monthly.sol); from then on the author comes for each month themselves. This
//! site holds no key and sends nothing: it hands out what a plan is to say, reads from the chain
//! what became of it, and tells each side what the other did.
use crate::accounts::notice;
use crate::db::now;
use crate::error::{self as err, Api, ApiError};
use crate::resolve::clean;
use crate::web::{limit, Maybe, Me, S};
use crate::{bindings, company, identity, projects, support, works, App, ChainCtx};
use akhuzan_market::crypto::{hex_decode, hex_encode, random};
use akhuzan_market::eth::{checksum, keccak256, parse_address};
use anyhow::{anyhow, Result};
use axum::extract::{Path, Query, State};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

const MOST: u128 = 1_000_000_000_000;
/// As the contract has it: two payments of one plan lie at least this far apart.
const APART: i64 = 21 * 86400;
/// By this day every plan of the month before is due; whoever has not come is reminded after it.
const REMIND: i64 = 25;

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

// ---------- the words of the contract

fn pad(a: &str) -> String { format!("{:0>64}", a.trim_start_matches("0x").to_lowercase()) }
fn call(sig: &str) -> String { format!("0x{}", hex_encode(&keccak256(sig.as_bytes())[..4])) }
fn topic(sig: &str) -> String { format!("0x{}", hex_encode(&keccak256(sig.as_bytes()))) }
fn num(h: &str) -> u128 { let t = h.trim_start_matches("0x").trim_start_matches('0'); if t.len() > 32 { u128::MAX } else { u128::from_str_radix(t, 16).unwrap_or(0) } }
fn text(h: &str) -> Option<String> { let b = hex_decode(h.trim_start_matches("0x"))?; let n = usize::from_str_radix(&hex_encode(b.get(32..64)?), 16).ok()?; String::from_utf8(b.get(64..64usize.checked_add(n)?)?.to_vec()).ok() }
/// The name the contract gives a plan: the reader's address and a number this site picked.
fn name_of(payer: &str, salt: &str) -> String { format!("0x{}", hex_encode(&keccak256(&hex_decode(&format!("{}{}", pad(payer), pad(salt))).unwrap_or_default()))) }

// ---------- what is kept

/// `opening` handed out, and on its way once it has a `tx`; `failed` never came to be; `active`;
/// `stopped` over here though the plan may stand on the chain; `cancelled` ended on the chain;
/// `ended` ran its months. `end` is 0 until the chain has shown the plan.
struct Sub { id: String, chain: u64, root: String, payer: String, to: String, amount: String, account: String, work: Option<String>, name: String, words: String, seen: String, project: Option<String>, company: Option<String>, said: i64, state: String, reason: Option<String>, began: i64, months: i64, end: i64, last: i64, paid: i64, missed: i64, tx: String }
const COLS: &str = "id,chain,root,payer,to_address,amount,account,work,name,words,state,reason,began,months,end_month,last_month,paid_at,missed,tx,seen,project,company,said_month";
fn row(r: &rusqlite::Row) -> rusqlite::Result<Sub> { Ok(Sub { id: r.get(0)?, chain: r.get::<_, i64>(1)? as u64, root: r.get(2)?, payer: r.get(3)?, to: r.get(4)?, amount: r.get(5)?, account: r.get(6)?, work: r.get(7)?, name: r.get(8)?, words: r.get(9)?, state: r.get(10)?, reason: r.get(11)?, began: r.get(12)?, months: r.get(13)?, end: r.get(14)?, last: r.get(15)?, paid: r.get(16)?, missed: r.get(17)?, tx: r.get(18)?, seen: r.get(19)?, project: r.get(20)?, company: r.get(21)?, said: r.get(22)? }) }
fn get(app: &App, wh: &str, p: impl rusqlite::Params) -> Vec<Sub> { app.db.run(|c| { let mut s = c.prepare(&format!("SELECT {COLS} FROM subs WHERE {wh}"))?; let r = s.query_map(p, row)?.collect(); r }).unwrap_or_default() }
fn told(app: &App, s: &Sub) { app.bus.me(&s.account, "sub", json!({"id": s.id, "root": s.root})); for r in [Some(&s.root), s.company.as_ref()].into_iter().flatten() { app.bus.say(format!("author:{r}"), "author", json!({"root": r})) } }
fn put(app: &App, s: &Sub, state: &str, reason: Option<&str>) { let _ = app.db.run(|c| c.execute("UPDATE subs SET state=?, reason=? WHERE id=?", params![state, reason, s.id])); told(app, s) }
fn say(app: &App, s: &Sub, what: &str) { notice(app, &s.account, "sub", json!({"root": s.root, "project": s.project, "name": s.project.as_deref().and_then(|p| projects::load(app, p)).map(|p| p.title).or_else(|| company::title(app, &s.root)).or_else(|| identity::kept(app, &s.root).and_then(|a| a.0.name)), "state": what, "amount": s.amount})) }
/// A project that is done takes no more, as far as this site goes. The author can end the plans
/// on the chain in one go, a company by its proposal; until then each reader is told how to.
pub fn closed_for(app: &App, wh: &str, k: &str, why: &str) { for s in get(app, &format!("{wh} AND state='active'"), [k]) { put(app, &s, "stopped", Some(why)); say(app, &s, why) } }
/// The payee can still take a month by it, whatever this site says of it.
const ALIVE: &str = "state IN ('active','stopped') AND last_month<end_month AND end_month>=";
fn alive(s: &Sub) -> bool { ["active", "stopped"].contains(&s.state.as_str()) && s.last < s.end && s.end >= month_of(now()) }
/// The plans that still stand on the chain: their names and what each brings a month.
pub fn standing(app: &App, wh: &str, k: &str) -> Vec<(String, u128)> { get(app, &format!("{wh} AND {ALIVE}?2"), params![k, month_of(now())]).into_iter().map(|s| (s.id, s.amount.parse().unwrap_or(0))).collect() }
fn paid(s: &Sub) -> support::Paid<'_> { support::Paid { plan: &s.id, chain: s.chain, root: &s.root, payer: &s.payer, to: &s.to, work: s.work.as_deref(), project: s.project.as_deref(), account: &s.account, name: &s.name, words: &s.words, seen: &s.seen } }
/// From when the author can take the next month, if there is one.
fn due(s: &Sub) -> Option<i64> { let at = start_of(s.last + 1).max(s.paid + APART).max(start_of(month_of(now()))); (month_of(at) <= s.end).then_some(at) }

// ---------- what an author asks, and who has subscribed to whom

pub fn priced(v: Option<String>) -> Api<Option<String>> { v.map(|v| v.parse::<u128>().ok().filter(|v| (1..=MOST).contains(v)).map(|v| v.to_string()).ok_or_else(|| err::form("price"))).transpose() }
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

fn contract(app: &App, chain: u64) -> Api<(&ChainCtx, &str)> { let c = app.chain(chain).ok_or_else(|| err::form("chain"))?; Ok((c, c.cfg.monthly.as_deref().ok_or_else(|| err::missing("monthly support on this chain"))?)) }
#[derive(Deserialize)]
pub struct Ask { chain: u64, payer: String }
/// What a wallet needs to know to sign its permission: how much is still promised to other
/// authors out of the same allowance, and how the coin names itself. What stands on the chain was
/// opened by that very wallet; what is only on its way counts for the account that said so.
pub async fn before(State(app): S, Me(a): Me, Query(q): Query<Ask>) -> Api<Json<Value>> {
    let (c, at) = contract(&app, q.chain)?;
    let p = parse_address(&q.payer).ok_or_else(|| err::form("payer"))?;
    let u = &c.cfg.usdc;
    let ask = |d: String| async move { c.rpc.eth_call(u, &d).await.map_err(|e| err::unread(e.to_string())) };
    let (n, name, version, allowed) = tokio::try_join!(ask(format!("{}{}", call("nonces(address)"), pad(&p))), ask(call("name()")), ask(call("version()")), ask(format!("{}{}{}", call("allowance(address,address)"), pad(&p), pad(at))))?;
    let m = month_of(now());
    let owed: u128 = get(&app, &format!("chain=?1 AND payer=?2 AND (state='opening' AND tx<>'' AND account=?3 OR {ALIVE}?4)"), params![q.chain as i64, p, a, m]).iter().map(|s| s.amount.parse::<u128>().unwrap_or(0) * if s.state == "opening" { s.months } else { (s.end - s.last.max(m - 1)).max(0) } as u128).sum();
    Ok(Json(json!({"now": now(), "nonce": num(&n).to_string(), "name": text(&name), "version": text(&version), "allowed": num(&allowed).to_string(), "owed": owed.to_string()})))
}
#[derive(Deserialize)]
pub struct Begin { root: String, #[serde(default)] work: Option<String>, #[serde(default)] project: Option<String>, chain: u64, payer: String, amount: String, months: i64, #[serde(default)] name: String, #[serde(default)] words: String, #[serde(default)] quiet: bool }
/// Hands out what the plan is to say. The reader's wallet does the rest; the plan is theirs when
/// the chain shows it under this very name, from this wallet and with these terms.
pub async fn begin(State(app): S, Me(a): Me, Json(q): Json<Begin>) -> Api<Json<Value>> {
    limit(&app, &a, "monthly", 12)?;
    contract(&app, q.chain)?;
    let root = q.root.to_lowercase();
    let payer = parse_address(&q.payer).ok_or_else(|| err::form("payer"))?;
    if !(1..=12).contains(&q.months) { return Err(err::form("months")) }
    let payee = match support::payable(&app, &root, q.work.as_deref(), q.project.as_deref()).await? { Ok(x) => x, Err(v) => return Err(ApiError::new(409, "E_NOT_NOW", v["no"].as_str().unwrap_or(""))) };
    let asked = match q.project.as_deref() { Some(p) => projects::load(&app, p).and_then(|p| p.price), None => company::load(&app, &root).map_or_else(|| price(&app, &root), |c| c.price) }.ok_or_else(|| err::coded(409, "E_NO_PRICE"))?;
    if asked != q.amount { return Err(err::coded(409, "E_PRICE")) }
    let to = payee.to;
    if to == payer { return Err(err::form("yourself")) }
    // One at a time: while an earlier plan stands on the chain the payee could take both months.
    let had = get(&app, &format!("root=?1 AND project IS ?2 AND (state='opening' AND tx<>'' AND account=?3 OR (account=?3 OR payer=?4) AND {ALIVE}?5)"), params![root, q.project, a, payer, month_of(now())]);
    for (state, code) in [("active", "E_SUBSCRIBED"), ("opening", "E_ON_ITS_WAY"), ("stopped", "E_STILL")] { if had.iter().any(|s| s.state == state) { return Err(err::coded(409, code)) } }
    let salt = format!("0x{}", hex_encode(&random::<32>()?));
    let id = name_of(&payer, &salt);
    let work = q.work.filter(|_| q.project.is_none()).filter(|w| works::author_of(&app, w).as_deref() == Some(&root));
    app.db.run(|d| d.execute("INSERT INTO subs(id,chain,root,payer,to_address,amount,account,work,name,words,state,began,months,seen,project,company,said_month) VALUES(?,?,?,?,?,?,?,?,?,?,'opening',?,?,?,?,?,?)", params![id, q.chain as i64, root, payer, to, asked, a, work, clean(&q.name, 30), clean(&q.words, 140), now(), q.months, support::seen(q.quiet), q.project, payee.company, /* what is said on subscribing is not yet a change */ 0]))?;
    Ok(Json(json!({"id": id, "salt": salt, "to": checksum(&to), "amount": asked, "months": q.months})))
}
fn own(app: &App, a: &str, id: &str) -> Api<Sub> { get(app, "id=? AND account=?", [id, a]).into_iter().next().ok_or_else(|| err::missing("subscription")) }
#[derive(Deserialize)]
pub struct Sent { tx: String }
/// The wallet has sent it: shown as on its way until the chain says more.
pub async fn sent(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Sent>) -> Api<Json<Value>> {
    let s = own(&app, &a, &id)?;
    if q.tx.len() != 66 || hex_decode(q.tx.trim_start_matches("0x")).is_none() { return Err(err::form("tx")) }
    app.db.run(|c| c.execute("UPDATE subs SET tx=? WHERE id=? AND state='opening'", [&q.tx.to_lowercase(), &s.id]))?;
    Ok(Json(json!({})))
}

// ---------- reading the chain

struct Seen { kind: usize, id: String, topics: Vec<String>, data: String, tx: String, log: i64, block: u64 }
const SIGNS: [&str; 5] = ["Opened(bytes32,address,address,uint96,uint24,uint24)", "Charged(bytes32,uint24)", "Missed(bytes32,uint24)", "Cancelled(bytes32,address)", "AllCancelled(address,address)"];

pub async fn run(app: Arc<App>) {
    let mut n = 0u64;
    loop {
        for c in app.chains.iter().filter(|c| c.cfg.monthly.is_some()) { if let Err(e) = look(&app, c).await { tracing::warn!("monthly on {}: {e:#}", c.cfg.id) } }
        if app.cfg.sample || n.is_multiple_of(6) { turn(&app); lost(&app).await }
        n += 1;
        tokio::time::sleep(Duration::from_secs(if app.cfg.sample { 1 } else { 10 })).await;
    }
}
/// Everything the contract said since the last look. What is not one of this site's is passed by.
async fn look(app: &Arc<App>, c: &ChainCtx) -> Result<()> {
    let at = c.cfg.monthly.as_deref().ok_or_else(|| anyhow!("no contract"))?;
    let key = format!("{}:{at}", c.cfg.id);
    let head = c.rpc.block_number().await?.saturating_sub(c.cfg.confirmations);
    let from: Option<i64> = app.db.run(|d| d.query_row("SELECT block FROM looked WHERE name=?", [&key], |r| r.get(0)).optional())?;
    let mark = |b: u64| app.db.run(|d| d.execute("INSERT OR REPLACE INTO looked VALUES(?,?)", params![key, b as i64]));
    let Some(from) = from else { mark(head)?; return Ok(()) };
    let mut a = from as u64 + 1;
    let signs: Vec<String> = SIGNS.iter().map(|s| topic(s)).collect();
    while a <= head {
        let b = head.min(a + 4999);
        let mut l: Vec<Seen> = c.logs.logs(&c.rpc, &json!({"address": at, "topics": [signs]}), a, b).await?.iter().filter_map(|x| {
            let t: Vec<String> = x["topics"].as_array()?.iter().filter_map(|t| t.as_str().map(str::to_lowercase)).collect();
            Some(Seen { kind: signs.iter().position(|s| Some(s) == t.first())?, id: t.get(1)?.clone(), topics: t, data: x["data"].as_str()?.trim_start_matches("0x").to_lowercase(), tx: x["transactionHash"].as_str()?.to_lowercase(), log: num(x["logIndex"].as_str()?) as i64, block: num(x["blockNumber"].as_str()?) as u64 })
        }).collect();
        l.sort_by_key(|x| (x.block, x.log));
        for x in &l {
            // All plans of one payee at once: the event names the payee and no plan.
            if x.kind == 4 {
                let to = format!("0x{}", x.id.get(26..).unwrap_or(""));
                for s in get(app, "chain=? AND to_address=? AND state IN ('active','stopped')", params![c.cfg.id as i64, to]) { over(app, &s, true) }
                continue
            }
            let Some(s) = get(app, "id=? AND chain=?", params![x.id, c.cfg.id as i64]).into_iter().next() else { continue };
            take(app, c, at, &s, x).await?
        }
        mark(b)?;
        a = b + 1;
    }
    Ok(())
}
async fn take(app: &Arc<App>, c: &ChainCtx, at: &str, s: &Sub, x: &Seen) -> Result<()> {
    let word = |i: usize| num(x.data.get(i * 64..i * 64 + 64).unwrap_or(""));
    let addr = |t: &str| format!("0x{}", t.get(t.len().saturating_sub(40)..).unwrap_or(""));
    match x.kind {
        0 => {
            let (first, end) = (word(1) as i64, word(2) as i64);
            // Another plan than was handed out is nobody's here: the page made it up, or the reader did.
            if s.end != 0 || addr(&x.topics[2]) != s.payer || addr(&x.topics[3]) != s.to || word(0).to_string() != s.amount || end - first + 1 != s.months { return Ok(()) }
            let t = c.rpc.block_time(x.block).await?;
            let shut = s.project.as_deref().is_some_and(|p| projects::load(app, p).is_none_or(|p| !p.open || p.hidden.is_some())) || s.company.as_deref().is_some_and(|c| company::load(app, c).is_none_or(|c| c.state != "open"));
            app.db.run(|d| d.execute("UPDATE subs SET state=?, reason=?, began=?, end_month=?, last_month=?, paid_at=?, tx=? WHERE id=?", params![if shut { "stopped" } else { "active" }, shut.then_some("closed"), t, end, first - 1, t, x.tx, s.id]))?;
            for h in company::hears(app, &s.root, s.project.as_deref()) { notice(app, &h, "subscribed", json!({"name": s.name, "words": s.words, "amount": s.amount, "project": s.project, "firm": company::firm(app, &s.root), "from": (!s.name.is_empty()).then_some(&s.account)})) }
        }
        1 => {
            let m = word(0) as i64;
            if s.end == 0 || m <= s.last { return Ok(()) }
            let t = c.rpc.block_time(x.block).await?;
            let first = app.db.run(|d| d.query_row("SELECT count(*) FROM charges WHERE sub=?", [&s.id], |r| r.get::<_, i64>(0)))? == 0;
            support::from_plan(app, paid(s), &x.tx, x.log, first).await?;
            app.db.run(|d| d.execute("INSERT OR IGNORE INTO charges VALUES(?,?,?)", params![s.id, m, x.tx]))?;
            app.db.run(|d| d.execute("UPDATE subs SET last_month=?, paid_at=?, missed=0, tx=?, reason=CASE WHEN state='active' THEN NULL ELSE reason END WHERE id=?", params![m, t, x.tx, s.id]))?;
            if s.state == "stopped" && !first { say(app, s, "after") }
            if s.state == "active" && m >= s.end { put(app, s, "ended", None); say(app, s, "ended") }
        }
        2 => {
            let (m, amount) = (word(0) as i64, s.amount.parse::<u128>()?);
            if s.state != "active" || m <= s.last || s.missed == m { return Ok(()) }
            // The mark is the author's transaction speaking; whether the wallet is short, the coin says.
            let (d1, d2) = (format!("{}{}", call("balanceOf(address)"), pad(&s.payer)), format!("{}{}{}", call("allowance(address,address)"), pad(&s.payer), pad(at)));
            let (has, may) = tokio::try_join!(c.rpc.eth_call(&c.cfg.usdc, &d1), c.rpc.eth_call(&c.cfg.usdc, &d2))?;
            let why = if num(&may) < amount { "revoked" } else if num(&has) < amount { "short" } else { return Ok(()) };
            app.db.run(|d| d.execute("UPDATE subs SET missed=?, reason=? WHERE id=?", params![m, why, s.id]))?;
            say(app, s, why);
        }
        _ => {
            if ["cancelled", "ended"].contains(&s.state.as_str()) { return Ok(()) }
            over(app, s, addr(&format!("0x{}", x.data)) != s.payer);
        }
    }
    told(app, s);
    Ok(())
}
/// What the chain says of a transaction: gone through, come to nothing, waiting, or unknown.
async fn fate(c: &ChainCtx, tx: &str) -> Result<&'static str> {
    let r = c.rpc.call("eth_getTransactionReceipt", json!([tx])).await?;
    if !r.is_null() { return Ok(if r["status"].as_str() == Some("0x1") { "through" } else { "failed" }) }
    Ok(if c.rpc.call("eth_getTransactionByHash", json!([tx])).await?.is_null() { "unknown" } else { "waiting" })
}
/// Said to be on its way an hour ago and still not there: given up, unless it is waiting. Should
/// the chain show the plan after all, it is taken up then.
async fn lost(app: &App) {
    for s in get(app, "state='opening' AND tx<>'' AND began<?", [now() - 3600]) {
        let Some(c) = app.chain(s.chain) else { continue };
        if let Ok(f) = fate(c, &s.tx).await { if f != "waiting" { put(app, &s, "failed", None) } }
    }
}
/// Ended on the chain. The reader hears of it when it was not they who did it.
fn over(app: &App, s: &Sub, author: bool) {
    if author && s.reason.as_deref() != Some("reader") { say(app, s, "author") }
    put(app, s, "cancelled", author.then_some("author"));
}
/// What time alone brings: plans that have run out, an address that is no longer the author's, and
/// the author's own reminders. A month the wallet was short for is over with that month.
fn turn(app: &App) {
    let m = month_of(now());
    let mut by: BTreeMap<String, Vec<Sub>> = BTreeMap::new();
    for s in get(app, "state='active'", []) { by.entry(s.company.clone().unwrap_or_else(|| s.root.clone())).or_default().push(s) }
    for (root, l) in by {
        // Who comes for the money, and where it goes: the author, or the people of the company.
        let (here, to, firm) = match company::load(app, &root) { Some(c) => (company::people(app, &root), Some(c.ledger), true), None => { let Some((a, _, _)) = identity::kept(app, &root) else { continue }; (a.here, if a.moved.is_some() { None } else { a.payout.map(|p| p.address) }, false) } };
        let (mut open, enough) = (0, support::is_enough(app, &root));
        for s in &l {
            if m > s.end { put(app, s, "ended", None); say(app, s, "ended") }
            else if to.as_ref() != Some(&s.to) { put(app, s, "stopped", Some("moved")); say(app, s, "moved") }
            else if s.missed != 0 && s.missed < m { let _ = app.db.run(|c| c.execute("UPDATE subs SET missed=0, reason=NULL WHERE id=?", [&s.id])); told(app, s) }
            else if s.last < m && s.missed != m && (s.project.is_some() || !enough) && due(s).is_some_and(|t| t <= now()) { open += 1 }
        }
        let step = if civil(now()).2 >= REMIND { 2 } else { 1 };
        if open > 0 && app.db.run(|c| c.execute("INSERT OR IGNORE INTO called VALUES(?,?,?)", params![root, m, step])).unwrap_or(0) > 0 { for h in &here { notice(app, h, "collect", json!({"step": step, "n": open, "company": firm.then_some(&root), "name": company::title(app, &root)})) } }
    }
}

// ---------- the author's side

/// Whom the author can come to now, whose month is not due yet, and who could not pay. A name
/// that was not told is not told here either.
pub async fn owing(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    let root = identity::root_of(&app, &a).ok_or_else(|| err::coded(403, "E_NOT_AUTHOR"))?;
    let who = identity::kept(&app, &root).map(|x| x.0);
    let to = who.as_ref().and_then(|x| x.payout.as_ref()).map(|p| p.address.clone());
    let (enough, verified) = (support::is_enough(&app, &root), bindings::joined(&app, &root));
    let l = get(&app, &format!("root=? AND company IS NULL AND {OWED}"), params![root, month_of(now())]);
    Ok(Json(json!({"to": to, "enough": enough, "verified": verified, "ends": start_of(month_of(now()) + 1), "chains": owed(&app, l, to.as_ref(), enough, true)})))
}
/// The same for a company, whose people come for it, whoever of them is signed in here: the
/// contract asks the company who they are. Names are for those it has told this site of.
pub async fn owing_to(State(app): S, Maybe(me): Maybe, Path(a): Path<String>) -> Api<Json<Value>> {
    let c = company::lately(&app, &a.to_lowercase(), 5).await.map_err(|_| err::missing("company"))?;
    let l = get(&app, &format!("company=? AND {OWED}"), params![c.address, month_of(now())]);
    let names = me.is_some_and(|m| company::is_member(&app, &c.address, &m));
    Ok(Json(json!({"to": c.ledger, "company": c.address, "enough": false, "verified": c.state == "open", "ends": start_of(month_of(now()) + 1), "chains": if c.state == "open" { owed(&app, l, Some(&c.ledger), false, names) } else { vec![] }})))
}
const OWED: &str = "(state='active' OR last_month=? AND state NOT IN ('opening','failed') OR state='stopped' AND reason='closed') ORDER BY began";
fn owed(app: &App, l: Vec<Sub>, to: Option<&String>, enough: bool, names: bool) -> Vec<Value> {
    let m = month_of(now());
    let mut v: BTreeMap<u64, Value> = BTreeMap::new();
    let mut later: BTreeMap<(u64, i64), (i64, u128)> = BTreeMap::new();
    let mut had: BTreeMap<u64, (i64, u128)> = BTreeMap::new();
    let sum = |s: &Sub| s.amount.parse::<u128>().unwrap_or(0);
    for s in l {
        let e = v.entry(s.chain).or_insert_with(|| json!({"now": [], "short": [], "still": []}));
        let one = json!({"id": s.id, "name": (names && !s.name.is_empty()).then_some(&s.name), "amount": s.amount, "project": s.project.as_deref().and_then(|p| projects::load(app, p)).map(|p| p.title), "reason": s.reason});
        let mut add = |k: &str| if let Some(l) = e[k].as_array_mut() { l.push(one.clone()) };
        if s.last == m { let x = had.entry(s.chain).or_default(); x.0 += 1; x.1 += sum(&s) }
        if s.state == "stopped" && s.reason.as_deref() == Some("closed") { add("still"); continue }
        if s.state != "active" || Some(&s.to) != to { continue }
        let Some(t) = due(&s) else { continue };
        if t > now() { let x = later.entry((s.chain, t.div_euclid(86400) + i64::from(t.rem_euclid(86400) > 0))).or_default(); x.0 += 1; x.1 += sum(&s) }
        // Enough is about the author; a project is closed on its own.
        else if s.project.is_none() && enough { }
        else if s.missed == m { add("short") } else { add("now") }
    }
    for ((c, day), (n, x)) in later { if let Some(e) = v.get_mut(&c) { if e["later"].is_null() { e["later"] = json!([]) } if let Some(l) = e["later"].as_array_mut() { l.push(json!({"at": day * 86400, "n": n, "sum": x.to_string()})) } } }
    for (c, (n, x)) in had { if let Some(e) = v.get_mut(&c) { e["had"] = json!({"n": n, "sum": x.to_string()}) } }
    v.into_iter().map(|(c, mut e)| { e["chain"] = json!(c); e }).collect()
}

// ---------- the words beside a subscription

/// The name stands beside the subscription; whoever gave none, or took it off, has no words there.
fn named(app: &App, s: &Sub) -> bool { !s.name.is_empty() && app.db.run(|c| c.query_row("SELECT 1 FROM supports WHERE plan=? AND state<>'hidden'", [&s.id], |_| Ok(())).optional()).ok().flatten().is_some() }
#[derive(Deserialize)]
pub struct Words { words: String }
/// A subscriber may write them anew once in each month, by the contract's calendar. What was
/// written with a single payment stays as it was given.
pub async fn reword(State(app): S, Me(a): Me, Path(id): Path<String>, Json(q): Json<Words>) -> Api<Json<Value>> {
    limit(&app, &a, "monthly", 12)?;
    let s = own(&app, &a, &id)?;
    if s.state != "active" || !named(&app, &s) { return Err(err::coded(409, "E_NO_WORDS")) }
    let (w, m) = (clean(&q.words, 140), month_of(now()));
    if w == s.words { return Ok(Json(json!({"words": w}))) }
    let done = app.db.tx(|c| -> rusqlite::Result<bool> {
        if c.execute("UPDATE subs SET words=?, said_month=? WHERE id=? AND said_month<?", params![w, m, s.id, m])? == 0 { return Ok(false) }
        c.execute("UPDATE supports SET words=? WHERE plan=?", params![w, s.id])?;
        Ok(true)
    })?;
    if !done { return Err(err::coded(409, "E_WORDS_ONCE")) }
    if !w.is_empty() { for h in company::hears(&app, &s.root, s.project.as_deref()) { notice(&app, &h, "reworded", json!({"name": s.name, "words": w, "project": s.project, "firm": company::firm(&app, &s.root), "from": s.account})) } }
    told(&app, &s);
    if let Some(w) = &s.work { app.bus.say(format!("work:{w}"), "work", json!({"id": w})) }
    Ok(Json(json!({"words": w})))
}

// ---------- the reader's own list

pub async fn mine(State(app): S, Me(a): Me) -> Api<Json<Value>> {
    let v: Vec<Value> = get(&app, "account=? AND state<>'failed' AND (state<>'opening' OR tx<>'') ORDER BY state IN ('active','opening') DESC, began DESC LIMIT 200", params![a]).iter().map(|s| json!({"id": s.id, "words": s.words, "named": named(&app, s), "said": s.said == month_of(now()), "chain": s.chain, "root": s.root, "name": company::title(&app, &s.root).or_else(|| identity::kept(&app, &s.root).and_then(|x| x.0.name)), "company": s.company.as_deref().map(|c| company::brief(&app, c)), "author": works::face_of(&app, &s.root), "amount": s.amount, "payer": s.payer, "state": s.state, "alive": alive(s), "reason": s.reason, "began": s.began, "next": if s.state == "active" { due(s) } else { None }, "enough": s.state == "active" && s.project.is_none() && s.last < month_of(now()) && support::is_enough(&app, &s.root), "tx": s.tx, "project": s.project.as_deref().and_then(|p| projects::brief_of(&app, p).or_else(|| projects::load(&app, p).map(|p| json!({"id": p.id, "title": p.title, "open": false, "gone": true}))))})).collect();
    Ok(Json(json!({"subs": v})))
}
/// Ends it here at once: this site no longer offers it to the author. The plan itself ends on the
/// chain, by the reader's own transaction. One that is still on its way cannot be ended yet; one
/// that came to nothing is put away.
pub async fn stop(State(app): S, Me(a): Me, Path(id): Path<String>) -> Api<Json<Value>> {
    let s = own(&app, &a, &id)?;
    match s.state.as_str() {
        "active" => put(&app, &s, "stopped", Some("reader")),
        "opening" => {
            let c = app.chain(s.chain).ok_or_else(|| err::form("chain"))?;
            if !s.tx.is_empty() && fate(c, &s.tx).await.map_err(|e| err::unread(e.to_string()))? != "failed" { return Err(err::coded(409, "E_ON_ITS_WAY")) }
            put(&app, &s, "failed", None)
        }
        _ => {}
    }
    Ok(Json(json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar() {
        for d in 0..80_000i64 { let t = d * 86400 + 3600; let (y, m, day) = civil(t); assert!((0..12).contains(&m) && (1..=31).contains(&day)); let s = start_of(y * 12 + m); assert_eq!(civil(s), (y, m, 1)); assert_eq!(s + (day - 1) * 86400 + 3600, t); }
        assert_eq!(month_of(1_798_434_000), 2026 * 12 + 11);
    }
    #[test]
    fn names_as_the_contract_has_them() {
        assert_eq!(name_of("0x00000000000000000000000000000000000a11ce", "0x0000000000000000000000000000000000000000000000000000000000000001"), "0x6203dd68657862fa26bd7c4a12a3a2b3bbf2220be739d51860c5d12e036c38ec");
        assert_eq!(topic(SIGNS[1]).len(), 66);
    }
}
