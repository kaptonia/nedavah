//! Who judges: judges and guilds, as they publish themselves on the Galeed registry. An address is
//! taken for what its own documents say it is. The name in them is the holder's own choice, so it
//! never stands without the address; only the guild in the configuration is vouched for.
use crate::db::now;
use crate::error::{self as err, Api};
use crate::resolve::clean;
use crate::web::S;
use crate::{identity, App};
use akhuzan_market::consts;
use akhuzan_market::crypto::{hex_decode, hex_encode};
use akhuzan_market::eth::keccak256;
use akhuzan_market::rpc::{http_client, Rpc};
use anyhow::Result;
use axum::extract::{Path, State};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seat { pub kind: String, pub address: String }
/// As many as Eravon takes for one listing.
pub const MOST: usize = 8;

/// What a document on the registry makes of the address that published it: (kind, name, whether
/// that is the document whose business the name is).
fn says(d: &Value) -> Option<(&'static str, String, bool)> {
    let (kind, own) = match d["kind"].as_str()? { "galeed.judge/1" => ("judge", true), "galeed.guildcard/1" => ("guild", true), "galeed.roster/1" | "galeed.guildamanah/1" => ("guild", false), _ => return None };
    Some((kind, clean(d["name"].as_str().unwrap_or(""), 40), own))
}
/// What a judge or guild asks of a case, from the quote it has published: shares of the price in
/// hundredths of a per cent, the rest in the token's units. `plain`: the fee is reckoned in the
/// token itself, so that what has to lie behind a case can be told from the price alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rates { pub premium: u64, pub fee: u64, pub fixed: u128, pub least: u128, pub most: u128, pub plain: bool }
impl Rates {
    /// As the standard lays a quote out: fifteen words (eravon.standard/1 §3).
    fn read(b: &[u8]) -> Option<Rates> {
        let w = |i: usize| b.get(i * 32..i * 32 + 32);
        let n = |i: usize| w(i).map(|w| if w[..16].iter().any(|b| *b != 0) { u128::MAX } else { u128::from_be_bytes(w[16..].try_into().unwrap_or_default()) });
        (b.len() == 15 * 32).then_some(())?;
        Some(Rates { premium: n(1)? as u64, fee: n(7)? as u64, fixed: n(6)?, least: n(8)?, most: n(9)?, plain: w(2)?.iter().all(|b| *b == 0) }).filter(|r| r.premium <= 10_000 && r.fee <= 10_000)
    }
    /// What the seller's deposit has to hold for one order at this price.
    pub fn deposit(&self, amount: u128) -> Option<u128> { self.plain.then(|| amount * u128::from(self.premium) / 10_000 + self.fixed.saturating_add(amount * u128::from(self.fee) / 10_000).max(self.least).min(self.most.max(self.least))) }
}
/// The quotes a document states for the contracts of today, by chain: (chain, hash, rates).
fn quotes(d: &Value) -> Vec<(u64, String, Rates)> {
    let q = if d["kind"] == "galeed.guildamanah/1" { &d["quotes"] } else { &d["body"]["quotes"] };
    q.as_object().into_iter().flatten().filter_map(|(k, v)| {
        let mut p = k.split(':');
        let chain = p.next()?.parse().ok()?;
        if p.next()? != consts::PROXY_CODE_HASH { return None }
        let b = hex_decode(v.as_str()?.trim_start_matches("0x"))?;
        Some((chain, format!("0x{}", hex_encode(&keccak256(&b))), Rates::read(&b)?))
    }).collect()
}
/// Whether a judge's own covenant takes cases on its own, or only those its guild draws it for.
fn alone(d: &Value) -> Option<bool> { match d["body"]["track"]["kind"].as_str()? { "guild" => Some(false), _ => Some(true) } }
fn document(l: &Value) -> Option<Value> {
    let b = hex_decode(l["data"].as_str()?.trim_start_matches("0x"))?;
    let n = u32::from_be_bytes(b.get(60..64)?.try_into().ok()?) as usize;
    serde_json::from_slice(b.get(64..64usize.checked_add(n)?)?).ok()
}
/// The block the registry stands from on a chain. Judges were on it before the Eravon contracts of
/// today were laid, so reading from those would miss them.
fn since(chain: u64, shops: u64) -> u64 { match chain { 1 => 26_496_122, 10 => 160_086_536, 8453 => 70_877_419, _ => shops } }
/// Reads what an address has published on every chain shops may be on, and keeps it.
pub async fn look(app: &App, address: &str) -> Result<Vec<(String, String)>> {
    let http = http_client(std::time::Duration::from_secs(12))?;
    let mut out: Vec<(&'static str, String, bool)> = vec![];
    let (mut asks, mut now_at, mut own_word) = (vec![], std::collections::BTreeMap::new(), None);
    for c in app.shop.chains() {
        let (rpc, logs) = (Rpc::new(http.clone(), c.rpc.clone()), Rpc::new(http.clone(), c.logs.clone()));
        let ls = logs.logs(&rpc, &json!({"address": consts::REGISTRY, "topics": [null, identity::topic(address)]}), since(c.id, c.logic_from.min(c.board_from)), rpc.block_number().await?).await?;
        for d in ls.iter().filter_map(document) {
            for (chain, hash, r) in quotes(&d) { now_at.insert(chain.to_string(), hash.clone()); asks.push((hash, r)); }
            own_word = alone(&d).or(own_word);
            let Some((kind, name, own)) = says(&d) else { continue };
            match out.iter_mut().find(|x| x.0 == kind) {
                None => out.push((kind, name, own)),
                Some(x) => if own || !x.2 { *x = (kind, name, own) },
            }
        }
    }
    app.db.tx(|c| -> rusqlite::Result<()> {
        c.execute("DELETE FROM arbiters WHERE address=?", [address])?;
        for (k, n, _) in &out { c.execute("INSERT INTO arbiters(address,kind,name,at,alone,quotes) VALUES(?,?,?,?,?,?)", params![address, k, n, now(), (*k == "judge").then_some(own_word).flatten(), json!(now_at).to_string()])?; }
        for (h, r) in &asks { c.execute("INSERT OR REPLACE INTO quotes VALUES(?,?,?,?,?,?,?)", params![h, r.premium as i64, r.fee as i64, r.fixed.to_string(), r.least.to_string(), r.most.to_string(), r.plain])?; }
        Ok(())
    })?;
    Ok(out.into_iter().map(|(k, n, _)| (k.to_string(), n)).collect())
}
fn known(app: &App, s: &Seat) -> Option<(String, i64)> { app.db.run(|c| c.query_row("SELECT name,at FROM arbiters WHERE address=? AND kind=?", [&s.address, &s.kind], |r| Ok((r.get(0)?, r.get(1)?)))).ok() }
pub fn ours(app: &App) -> Seat { Seat { kind: "guild".into(), address: app.cfg.guild.address.clone() } }

/// The rates behind a quote's hash; for our own guild those of the configuration, until its quote has been read.
pub fn rates(app: &App, s: &Seat, hash: &str) -> Option<Rates> {
    let n = |x: String| x.parse().unwrap_or(u128::MAX);
    app.db.run(|c| c.query_row("SELECT premium,fee,fixed,least,most,plain FROM quotes WHERE hash=?", [hash], |r| Ok(Rates { premium: r.get::<_, i64>(0)? as u64, fee: r.get::<_, i64>(1)? as u64, fixed: n(r.get(2)?), least: n(r.get(3)?), most: n(r.get(4)?), plain: r.get(5)? })).optional()).ok().flatten()
        .or_else(|| (*s == ours(app)).then(|| Rates { premium: app.cfg.guild.premium_bps, fee: app.cfg.guild.fee_bps, fixed: 0, least: 0, most: u128::MAX, plain: true }))
}
/// The quote it asks for today on the first of the shops' chains it has one for.
fn today(app: &App, s: &Seat) -> String {
    let q: Value = app.db.run(|c| c.query_row("SELECT quotes FROM arbiters WHERE address=? AND kind=?", [&s.address, &s.kind], |r| r.get::<_, Option<String>>(0))).ok().flatten().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    app.cfg.shops.iter().find_map(|c| q[c.id.to_string()].as_str()).unwrap_or_default().to_string()
}
/// For a page: each with its address and what it asks. Names and quotes a day old are read again
/// behind the page's back.
pub fn told(app: &Arc<App>, l: &[Seat]) -> Value { told_at(app, &l.iter().map(|s| (s.clone(), today(app, s))).collect::<Vec<_>>()) }
/// The same for a listing, whose terms fix the quote each is taken at.
pub fn told_at(app: &Arc<App>, l: &[(Seat, String)]) -> Value {
    json!(l.iter().map(|(s, hash)| {
        let (g, k, r) = (&app.cfg.guild, known(app, s), rates(app, s, hash));
        let unread = k.as_ref().is_none_or(|k| now() - k.1 > 86400) || !hash.is_empty() && app.db.run(|c| c.query_row("SELECT 1 FROM quotes WHERE hash=?", [hash], |_| Ok(())).optional()).ok().flatten().is_none();
        if unread && app.limits.take(&s.address, "arbiter", 1) { let (a, w) = (app.clone(), s.address.clone()); tokio::spawn(async move { if look(&a, &w).await.is_ok() { a.bus.say("shop:all", "shop", json!({})) } }); }
        let mut v = if *s == ours(app) { json!({"kind": s.kind, "address": s.address, "name": g.name, "nameEn": g.name_en, "site": g.site, "ours": true}) } else { json!({"kind": s.kind, "address": s.address, "name": k.map(|k| k.0).filter(|n| !n.is_empty()), "ours": false}) };
        if let Some(r) = r { v["premiumBps"] = json!(r.premium); v["feeBps"] = json!(r.fee); if r.plain && r.fixed.max(r.least) > 0 { v["feeLeast"] = json!(akhuzan_market::num::price(&r.fixed.max(r.least).to_string(), consts::DECIMALS)) } }
        v
    }).collect::<Vec<_>>())
}

/// What an address is, asked before it is chosen.
pub async fn show(State(app): S, crate::web::Me(a): crate::web::Me, Path(address): Path<String>) -> Api<Json<Value>> {
    crate::web::limit(&app, &a, "arbiters", 30)?;
    let w = crate::accounts::address(&address)?;
    let l = look(&app, &w).await.map_err(|e| err::unread(e.to_string()))?;
    if l.is_empty() && w != app.cfg.guild.address { return Err(err::coded(404, "E_ARBITER")) }
    if !l.iter().any(|x| x.0 == "guild") { only_with_its_guild(&app, &w)? }
    let l: Vec<Seat> = if w == app.cfg.guild.address { vec![ours(&app)] } else { l.into_iter().map(|(kind, _)| Seat { kind, address: w.clone() }).collect() };
    Ok(Json(json!({"found": told(&app, &l)})))
}
/// A judge who takes cases only when its guild draws it cannot be named for itself: an order would
/// find nobody to take it.
fn only_with_its_guild(app: &App, a: &str) -> Api<()> {
    let w: Option<bool> = app.db.run(|c| c.query_row("SELECT alone FROM arbiters WHERE address=? AND kind='judge'", [a], |r| r.get(0)).optional())?.flatten();
    if w == Some(false) { Err(err::coded(422, "E_BENCH_ONLY")) } else { Ok(()) }
}
/// Checks a seller's choice: one to eight, each address once, each what it is said to be.
pub async fn chosen(app: &App, l: Vec<Seat>) -> Api<Vec<Seat>> {
    if l.is_empty() || l.len() > MOST { return Err(err::form("panel")) }
    let mut out: Vec<Seat> = vec![];
    for s in l {
        let s = Seat { address: crate::accounts::address(&s.address)?, kind: s.kind };
        if !["judge", "guild"].contains(&s.kind.as_str()) || out.iter().any(|x| x.address == s.address) { return Err(err::form("panel")) }
        if s != ours(app) && known(app, &s).is_none() && !look(app, &s.address).await.map_err(|e| err::unread(e.to_string()))?.iter().any(|x| x.0 == s.kind) { return Err(err::coded(422, "E_ARBITER")) }
        if s.kind == "judge" { only_with_its_guild(app, &s.address)? }
        out.push(s);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_quote_and_the_deposit_it_asks() {
        let mut b = vec![0u8; 480];
        b[12] = 1; b[63] = 250; b[7 * 32 + 30] = 1; b[7 * 32 + 31] = 244; for x in &mut b[9 * 32..10 * 32] { *x = 0xff }
        let r = Rates::read(&b).unwrap();
        assert_eq!((r.premium, r.fee, r.plain, r.deposit(1_000_000)), (250, 500, true, Some(75_000)));
        b[8 * 32 + 29] = 1; b[8 * 32 + 30] = 0x86; b[8 * 32 + 31] = 0xa0; // at least 0.1
        assert_eq!(Rates::read(&b).unwrap().deposit(1_000_000), Some(125_000));
        b[2 * 32 + 31] = 1; // reckoned in another coin
        assert_eq!(Rates::read(&b).unwrap().deposit(1), None);
        assert!(Rates::read(&b[1..]).is_none());
        let d = json!({"body": {"track": {"kind": "guild"}, "quotes": {format!("8453:{}:0xabc", consts::PROXY_CODE_HASH): format!("0x{}", hex_encode(&b)), "8453:0xother:0xabc": "0x00"}}});
        assert_eq!(quotes(&d).len(), 1);
        assert_eq!((alone(&d), alone(&json!({"kind": "galeed.judge/1"})), alone(&json!({"body": {"track": {"kind": "personal"}}}))), (Some(false), None, Some(true)));
    }
    #[test]
    fn what_a_document_says() {
        assert_eq!(says(&json!({"kind": "galeed.judge/1", "name": "甲"})), Some(("judge", "甲".into(), true)));
        assert_eq!(says(&json!({"kind": "galeed.guildamanah/1"})), Some(("guild", String::new(), false)));
        assert_eq!(says(&json!({"entryType": "genesis", "judge": "0x"})), None);
        let doc = br#"{"kind":"galeed.judge/1"}"#;
        let mut d = vec![0u8; 64]; d[31] = 32; d[63] = doc.len() as u8; d.extend_from_slice(doc);
        assert_eq!(document(&json!({"data": format!("0x{}", akhuzan_market::crypto::hex_encode(&d))})).unwrap()["kind"], "galeed.judge/1");
        d[60] = 0xff;
        assert!(document(&json!({"data": format!("0x{}", akhuzan_market::crypto::hex_encode(&d))})).is_none());
    }
}
