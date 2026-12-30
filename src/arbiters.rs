//! Who judges: judges and guilds, as they publish themselves on the Galeed registry. An address is
//! taken for what its own documents say it is. The name in them is the holder's own choice, so it
//! never stands without the address; only the guild in the configuration is vouched for.
use crate::db::now;
use crate::error::{self as err, Api};
use crate::resolve::clean;
use crate::web::S;
use crate::{identity, App};
use akhuzan_market::consts;
use akhuzan_market::crypto::hex_decode;
use akhuzan_market::rpc::{http_client, Rpc};
use anyhow::Result;
use axum::extract::{Path, State};
use axum::Json;
use rusqlite::params;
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
    for c in app.shop.chains() {
        let (rpc, logs) = (Rpc::new(http.clone(), c.rpc.clone()), Rpc::new(http.clone(), c.logs.clone()));
        let ls = logs.logs(&rpc, &json!({"address": consts::REGISTRY, "topics": [null, identity::topic(address)]}), since(c.id, c.logic_from.min(c.board_from)), rpc.block_number().await?).await?;
        for (kind, name, own) in ls.iter().filter_map(document).filter_map(|d| says(&d)) {
            match out.iter_mut().find(|x| x.0 == kind) {
                None => out.push((kind, name, own)),
                Some(x) => if own || !x.2 { *x = (kind, name, own) },
            }
        }
    }
    app.db.tx(|c| -> rusqlite::Result<()> {
        c.execute("DELETE FROM arbiters WHERE address=?", [address])?;
        for (k, n, _) in &out { c.execute("INSERT INTO arbiters VALUES(?,?,?,?)", params![address, k, n, now()])?; }
        Ok(())
    })?;
    Ok(out.into_iter().map(|(k, n, _)| (k.to_string(), n)).collect())
}
fn known(app: &App, s: &Seat) -> Option<(String, i64)> { app.db.run(|c| c.query_row("SELECT name,at FROM arbiters WHERE address=? AND kind=?", [&s.address, &s.kind], |r| Ok((r.get(0)?, r.get(1)?)))).ok() }
pub fn ours(app: &App) -> Seat { Seat { kind: "guild".into(), address: app.cfg.guild.address.clone() } }

/// For a page: each with its address, and our own guild with its rates. Names a day old are read
/// again behind the page's back.
pub fn told(app: &Arc<App>, l: &[Seat]) -> Value {
    json!(l.iter().map(|s| {
        let g = &app.cfg.guild;
        if *s == ours(app) { return json!({"kind": s.kind, "address": s.address, "name": g.name, "nameEn": g.name_en, "site": g.site, "ours": true, "premiumBps": g.premium_bps, "feeBps": g.fee_bps}) }
        let k = known(app, s);
        if k.as_ref().is_none_or(|k| now() - k.1 > 86400) && app.limits.take(&s.address, "arbiter", 1) { let (a, w) = (app.clone(), s.address.clone()); tokio::spawn(async move { let _ = look(&a, &w).await; }); }
        json!({"kind": s.kind, "address": s.address, "name": k.map(|k| k.0).filter(|n| !n.is_empty()), "ours": false})
    }).collect::<Vec<_>>())
}

/// What an address is, asked before it is chosen.
pub async fn show(State(app): S, crate::web::Me(a): crate::web::Me, Path(address): Path<String>) -> Api<Json<Value>> {
    crate::web::limit(&app, &a, "arbiters", 30)?;
    let w = crate::accounts::address(&address)?;
    let l = look(&app, &w).await.map_err(|e| err::unread(e.to_string()))?;
    if l.is_empty() && w != app.cfg.guild.address { return Err(err::coded(404, "E_ARBITER")) }
    let l: Vec<Seat> = if w == app.cfg.guild.address { vec![ours(&app)] } else { l.into_iter().map(|(kind, _)| Seat { kind, address: w.clone() }).collect() };
    Ok(Json(json!({"found": told(&app, &l)})))
}
/// Checks a seller's choice: one to eight, each address once, each what it is said to be.
pub async fn chosen(app: &App, l: Vec<Seat>) -> Api<Vec<Seat>> {
    if l.is_empty() || l.len() > MOST { return Err(err::form("panel")) }
    let mut out: Vec<Seat> = vec![];
    for s in l {
        let s = Seat { address: crate::accounts::address(&s.address)?, kind: s.kind };
        if !["judge", "guild"].contains(&s.kind.as_str()) || out.iter().any(|x| x.address == s.address) { return Err(err::form("panel")) }
        if s != ours(app) && known(app, &s).is_none() && !look(app, &s.address).await.map_err(|e| err::unread(e.to_string()))?.iter().any(|x| x.0 == s.kind) { return Err(err::coded(422, "E_ARBITER")) }
        out.push(s);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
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
