//! Zikaron records and authorizations, tied to works.
//!
//! The law code decides whether each hop of an authorization stands; this file reads the chain
//! for it. Three more things are asked here, because a sound chain of grants says nothing of
//! them: that the first issuer is the verified author of the original, that what was granted is
//! the very record tied to the original, and that the last grantee is the author of this work.
use crate::accounts::notice;
use crate::db::now;
use crate::error::{self as err, Api, ApiError};
use crate::identity::{self, addr, q, topic, ACCEDED, ANCHORED};
use crate::web::{limit, Me, S};
use crate::{works, App};
use akhuzan_market::crypto::hex_encode;
use anyhow::{anyhow, Result};
use axum::extract::{Path, State};
use axum::Json;
use base64::Engine;
use futures_util::stream::{self, StreamExt, TryStreamExt};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;
use std::time::Duration;
use zikaron::json::Value as Z;
use zikaron_kit::v2::{doc::{self, Accepted}, kit, read};

const REVOKED: &str = "0x6e70be4be1a4aebd688b5523bd8b6278acac3963d71ebf2bd5ea50757047664b";
const WEEK: i64 = 7 * 86400;

fn to_z(v: &Value) -> Result<Z> { zikaron::json::parse_tests_1_3(v.to_string().as_bytes()).map_err(|_| anyhow!("input shape")) }
fn from_z(v: &Z) -> Value { serde_json::from_slice(&zikaron::json::canon_bytes(v)).unwrap_or_default() }
fn signer(e: &Accepted) -> String { match e { Accepted::V1(e) => e.author.clone(), Accepted::V2(e) => e.author.clone() } }
fn kind(e: &Accepted) -> String { match e { Accepted::V1(e) => e.entry_type.clone(), Accepted::V2(e) => e.entry_type.clone() } }
fn text(e: &Accepted, k: &str) -> Option<String> { e.body().member(k).and_then(Z::as_str).map(str::to_string) }

// ---------- what was handed in

#[derive(Default)]
struct Bundle { hops: BTreeMap<String, Vec<u8>>, last: Option<String>, pile: BTreeMap<String, Vec<u8>>, terms: BTreeMap<String, (String, String)>, root: Option<(String, String)>, originals: bool }

/// Reads authorization files and codes, several at a time: a long chain does not fit in one.
fn take(files: &[Vec<u8>]) -> Api<Bundle> {
    let bad = |c| err::coded(422, c);
    let mut b = Bundle::default();
    for f in files {
        let code: Vec<u8> = if f.starts_with(b"zikaron-kit-file/1") {
            let en = kit::parse_one_file(f).map_err(|_| bad("E_PACKAGE"))?;
            let v = from_z(&kit::verify_grant_package(&en));
            if v["verdict"] != "GP_OK" { return Err(bad(if en.contains_key("files/zikaron-grant.txt") { "E_PACKAGE" } else { "E_NOT_GRANT" })) }
            b.originals |= v["contents"].as_array().is_some_and(|a| !a.is_empty());
            for (p, x) in &en {
                if p.starts_with("entries/") { if let Ok(e) = doc::accept(x) { b.pile.insert(e.id_hex(), x.clone()); } }
                if let Some(rest) = p.strip_prefix("files/terms/") { let name = rest.rsplit('/').next().unwrap_or("").to_string(); if let Ok(t) = std::str::from_utf8(x) { b.terms.insert(doc::doc_id(x), (name, t.chars().take(20_000).collect())); } else { b.terms.insert(doc::doc_id(x), (name, String::new())); } }
            }
            if let (Some(r), Some(h)) = (v["root"].as_str(), v["hops"][0].as_str()) { b.root = Some((h.into(), r.into())) }
            en["files/zikaron-grant.txt"].clone()
        } else {
            let s: Vec<u8> = f.iter().copied().filter(|c| !c.is_ascii_whitespace()).collect();
            if !s.starts_with(b"zikaron-grant:") { return Err(bad("E_NOT_GRANT")) }
            s
        };
        let hops = doc::badge_decode(&code).map_err(|e| bad(if format!("{:?}", e.token).contains("Incomplete") { "E_UPSTREAM" } else { "E_PACKAGE" }))?;
        b.last = hops.last().map(|h| h.id_hex());
        for h in hops { b.hops.insert(h.id_hex(), h.bytes().to_vec()); }
    }
    Ok(b)
}
/// The hops from the original author's grant to the last one, by what each says it stands on.
fn line(b: &Bundle) -> Api<Vec<Accepted>> {
    let all: Vec<Accepted> = b.hops.values().filter_map(|x| doc::accept(x).ok()).collect();
    let above: HashSet<String> = all.iter().filter_map(|h| text(h, "upstream")).collect();
    let mut at = all.iter().find(|h| !above.contains(&h.id_hex())).map(|h| h.id_hex()).or_else(|| b.last.clone());
    let mut out = Vec::new();
    while let Some(id) = at { let h = b.hops.get(&id).and_then(|x| doc::accept(x).ok()).ok_or_else(|| err::coded(422, "E_UPSTREAM"))?; at = text(&h, "upstream"); out.push(h); if out.len() > 12 { return Err(err::coded(422, "E_PACKAGE")) } }
    out.reverse();
    if out.is_empty() { return Err(err::coded(422, "E_NOT_GRANT")) }
    // A grant without the revocation member can be withdrawn where nobody outside sees it.
    if out.iter().any(|h| !read::member_of(h).carried) { return Err(err::coded(422, "E_OLD_GRANT")) }
    Ok(out)
}

// ---------- the chain

async fn heads(app: &App) -> Result<Vec<u64>> { let mut v = Vec::new(); for c in &app.chains { v.push(c.rpc.block_number().await?) } Ok(v) }

/// Anchors of these entries by these keys, on every chain, and the ranges they were read in.
async fn anchors(app: &App, heads: &[u64], senders: &BTreeSet<String>, ids: &BTreeSet<String>) -> Result<(Vec<Value>, Vec<Value>)> {
    let (mut out, mut basis) = (Vec::new(), Vec::new());
    for (i, c) in app.chains.iter().enumerate() {
        if heads[i] < c.cfg.registry_from { continue }
        let mut regs = vec![c.cfg.registry.clone(), c.cfg.revocation.clone()];
        regs.sort();
        basis.push(json!({"chainId": c.cfg.id, "fromBlock": c.cfg.registry_from, "toBlock": heads[i], "registries": regs, "senders": senders}));
        let f = json!({"address": regs, "topics": [ANCHORED, senders.iter().map(|s| topic(s)).collect::<Vec<_>>(), ids]});
        let ls = c.logs.logs(&c.rpc, &f, c.cfg.registry_from, heads[i]).await?;
        let found: Vec<Option<identity::Anchor>> = stream::iter(ls).map(|l| async move {
            let t: Vec<&str> = l["topics"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if t.len() != 3 || l["data"].as_str().is_some_and(|d| d != "0x") { return Ok(None) }
            identity::anchor(app, i, &l, &addr(t[1]), &t[2].to_lowercase()).await
        }).buffered(6).try_collect().await?;
        for a in found.into_iter().flatten() { out.push(json!({"chainId": c.cfg.id, "blockNumber": a.block, "blockTimestamp": a.time, "tx": a.tx, "sender": a.sender, "hash": a.hash, "verdict": a.verdict})) }
    }
    Ok((out, basis))
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Hop {
    pub id: String,
    pub issuer: String,
    pub grantee: String,
    pub work: String,
    pub scope: Option<String>,
    pub terms: Option<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub anchored: Option<i64>,
    /// `ok`, `revoked`, `waiting`, `unknown` or `broken`; the window is judged when shown.
    pub stand: String,
    pub revoked_at: Option<i64>,
    pub revoked_by: Option<String>,
    /// Its issuer's ledger did not come along, so its completeness was not read.
    pub partial: bool,
}

async fn hop(app: &App, heads: &[u64], b: &Bundle, chain: &[Accepted], k: usize) -> Result<(Hop, read::Hop)> {
    let g = &chain[k];
    let (id, by) = (g.id_hex(), signer(g));
    let mut h = Hop { id: id.clone(), issuer: by.clone(), grantee: text(g, "grantee").unwrap_or_default(), work: text(g, "work").unwrap_or_default(), scope: text(g, "scope_md").map(|s| crate::resolve::clean(&s, 4000)), terms: text(g, "terms"), stand: "unknown".into(), ..Default::default() };
    if let Some(w) = g.body().member("window") { let n = |k| w.member(k).and_then(Z::as_int).map(|x| x as i64); h.from = n("from"); h.to = n("to"); }
    let place = read::member_of(g).well_formed;
    let Some((i, c)) = app.chains.iter().enumerate().find(|(_, c)| place.as_ref().is_some_and(|(id, at)| *id == c.cfg.id && *at == c.cfg.revocation)) else { return Ok((h, (g.bytes().to_vec(), None, None))) };
    let mut roots = BTreeSet::from([by.clone()]);
    roots.extend(text(g, "ledger"));
    let named = if b.pile.is_empty() { None } else if k == 0 { b.root.as_ref().filter(|r| r.0 == id).map(|r| r.1.clone()) } else { Some(text(&chain[k - 1], "grantee").unwrap_or_default()) };
    roots.extend(named.clone());
    let mut acc: BTreeMap<(u64, u64, u64), Value> = BTreeMap::new();
    for topics in [json!([ACCEDED, null, [topic(&by)]]), Value::Null] {
        let t = if topics.is_null() { json!([ACCEDED, null, null, roots.iter().map(|r| topic(r)).collect::<Vec<_>>()]) } else { topics };
        for l in c.logs.logs(&c.rpc, &json!({"address": c.cfg.book, "topics": t}), c.cfg.book_from, heads[i]).await? {
            let t: Vec<&str> = l["topics"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if t.len() != 4 { continue }
            let p = (q(&l, "blockNumber").unwrap_or(0), q(&l, "transactionIndex").unwrap_or(0), q(&l, "logIndex").unwrap_or(0));
            roots.insert(addr(t[3]));
            acc.insert(p, json!({"chainId": c.cfg.id, "blockNumber": p.0, "txIndex": p.1, "logIndex": p.2, "holder": addr(t[1]), "to": addr(t[2]), "root": addr(t[3])}));
        }
    }
    let mut revs = Vec::new();
    for l in c.logs.logs(&c.rpc, &json!({"address": c.cfg.revocation, "topics": [REVOKED, null, [id]]}), c.cfg.registry_from, heads[i]).await? {
        let t: Vec<&str> = l["topics"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if t.len() != 3 { continue }
        if let Some(a) = identity::anchor(app, i, &l, &addr(t[1]), &id).await? { revs.push((a.time, json!({"chainId": c.cfg.id, "blockNumber": a.block, "txIndex": q(&l, "transactionIndex").unwrap_or(0), "logIndex": q(&l, "logIndex").unwrap_or(0), "tx": a.tx, "sender": a.sender, "grant": id, "verdict": a.verdict}))) }
    }
    let nj = json!({"basis": {"chainId": c.cfg.id, "fromBlock": c.cfg.registry_from, "toBlock": heads[i], "revocationContract": c.cfg.revocation, "book": c.cfg.book, "bookFromBlock": c.cfg.book_from}, "revocations": revs.iter().map(|r| r.1.clone()).collect::<Vec<_>>(), "accessions": acc.values().collect::<Vec<_>>()});
    let notices = read::load_notices(&to_z(&nj)?).ok_or_else(|| anyhow!("notice input"))?;
    let member = read::member_of(g);
    let root = named.unwrap_or_else(|| read::derived_root(g, &member, None, Some(&notices)));
    let lineage = notices.lineage(&root);
    let mut senders: BTreeSet<String> = lineage.iter().cloned().collect();
    senders.insert(by.clone());
    for x in b.pile.values() { if let Ok(e) = doc::accept(x) { if kind(&e) == "succession" { senders.extend(text(&e, "to")) } } }
    let mut ids: BTreeSet<String> = b.pile.keys().cloned().collect();
    ids.insert(id.clone());
    let (an, basis) = anchors(app, heads, &senders, &ids).await?;
    let first = an.iter().filter(|a| a["hash"] == id.as_str() && a["verdict"] == "counted").filter_map(|a| a["blockTimestamp"].as_i64()).min();
    let input = json!({"root": root, "pile": b.pile.values().map(|x| format!("0x{}", hex_encode(x))).collect::<Vec<_>>(), "anchors": an, "basis": {"chains": basis}});
    let view = read::load_view(&to_z(&input)?, Some(g.bytes())).ok_or_else(|| anyhow!("audit input"))?;
    if let Some(at) = read::withdrawing_notice(g.bytes(), Some(&view), Some(&notices)) { if let Some(r) = revs.iter().find(|r| r.1["blockNumber"] == at.0 && r.1["logIndex"] == at.2) { h.revoked_at = Some(r.0); h.revoked_by = r.1["sender"].as_str().map(str::to_string) } }
    h.issuer = root;
    h.anchored = first;
    if !lineage.contains(&by) { h.stand = "broken".into() }
    Ok((h, (g.bytes().to_vec(), Some(view), Some(notices))))
}

/// Reads the whole chain of grants and lets the law code judge each hop.
async fn check(app: &App, b: &Bundle) -> Result<Vec<Hop>> {
    let chain = line(b).map_err(|e| anyhow!("{}", e.code))?;
    let heads = heads(app).await?;
    let (mut hops, mut inputs) = (Vec::new(), Vec::new());
    for k in 0..chain.len() { let (h, i) = hop(app, &heads, b, &chain, k).await?; hops.push(h); inputs.push(i) }
    let r = from_z(&read::chain_check(&inputs, Some(now().max(0) as u64)));
    for (k, h) in hops.iter_mut().enumerate() {
        let st = |n: usize| r["hops"][k]["checks"][n - 1]["state"].as_str().unwrap_or("UNKNOWN").to_string();
        h.partial = st(2) == "UNKNOWN";
        if h.stand == "broken" || st(1) == "FAIL" || st(2) == "FAIL" || st(3) == "FAIL" || (k > 0 && r["links"][k - 1] == json!(false)) { h.stand = "broken".into(); continue }
        h.stand = match (st(6).as_str(), st(4).as_str()) { ("FAIL", _) => "revoked", ("UNKNOWN", _) => "unknown", (_, "PASS") => "ok", (_, "UNKNOWN") => "waiting", _ => "broken" }.into();
    }
    Ok(hops)
}

// ---------- what the page says

/// The state of an authorization at this moment, and the hop it is about.
fn state(hops: &[Hop], me: &[String], origin: Origin, t: i64) -> (&'static str, Option<usize>) {
    let last = hops.len().saturating_sub(1);
    let Some(l) = hops.last() else { return ("none", None) };
    if !me.contains(&l.grantee) { return ("not-author", Some(last)) }
    if let Some(i) = hops.iter().position(|h| h.stand == "broken") { return ("broken", Some(i)) }
    match origin {
        Origin::None => return ("no-origin", None),
        Origin::NoAuthor => return ("origin-unverified", None),
        Origin::Author(own, rec) => {
            if !own.contains(&hops[0].issuer) { return ("other-issuer", Some(0)) }
            if rec.is_empty() { return ("no-record", None) }
            // Any version of the original will do, and every hop is about the same one.
            if !rec.contains(&hops[0].work) || hops.iter().any(|h| h.work != hops[0].work) { return ("other-work", None) }
        }
    }
    let late = |h: &Hop| h.to.is_some_and(|x| t > x);
    if l.stand == "revoked" { return ("revoked", Some(last)) }
    if let Some(i) = hops[..last].iter().position(|h| h.stand == "revoked" || late(h)) { return ("upstream", Some(i)) }
    if late(l) { return ("expired", Some(last)) }
    if let Some(i) = hops.iter().position(|h| h.stand == "unknown") { return ("unknown", Some(i)) }
    if let Some(i) = hops.iter().position(|h| h.stand == "waiting") { return ("waiting", Some(i)) }
    if let Some(i) = hops.iter().position(|h| h.from.is_some_and(|x| t < x)) { return ("early", Some(i)) }
    if let Some((i, _)) = hops.iter().enumerate().filter_map(|(i, h)| h.to.map(|x| (i, x))).min_by_key(|x| x.1).filter(|x| x.1 - t < WEEK) { return ("soon", Some(i)) }
    ("ok", None)
}
/// The original's author, by every address that is theirs, and the fingerprints of its records.
enum Origin { None, NoAuthor, Author(Vec<String>, Vec<String>) }
fn own(app: &App, root: &str) -> Vec<String> { identity::ledgers(app, root).into_keys().collect() }
fn origin_of(app: &App, w: Option<&str>) -> Origin {
    let Some(w) = w.filter(|w| works::title(app, w).is_some()) else { return Origin::None };
    match works::author_of(app, w) { None => Origin::NoAuthor, Some(r) => Origin::Author(own(app, &r), rows(app, w).iter().filter_map(|x| x["content"].as_str().map(str::to_string)).collect()) }
}

struct Kept { badge: String, pile: Vec<u8>, origin: Option<String>, hops: Vec<Hop>, terms: Value, at: i64, checked: Option<i64>, by: String, state: String, failed: Option<i64> }
fn kept(app: &App, w: &str) -> Option<Kept> {
    app.db.run(|c| c.query_row("SELECT badge,package,origin,facts,at,checked_at,by_account,state,failed_at FROM grants WHERE work=?", [w], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<Vec<u8>>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?, r.get::<_, Option<i64>>(5)?, r.get::<_, String>(6)?, r.get::<_, String>(7)?, r.get::<_, Option<i64>>(8)?))).optional()).ok().flatten()
        .map(|(badge, pile, origin, f, at, checked, by, state, failed)| { let f: Value = serde_json::from_str(&f).unwrap_or_default(); Kept { badge, pile: pile.unwrap_or_default(), origin, hops: serde_json::from_value(f["hops"].clone()).unwrap_or_default(), terms: f["terms"].clone(), at, checked, by, state, failed } })
}
fn now_state(app: &App, w: &str, k: &Kept) -> (&'static str, Option<usize>) { state(&k.hops, &works::author_of(app, w).map(|r| own(app, &r)).unwrap_or_default(), origin_of(app, k.origin.as_deref()), now()) }

pub fn grant_json(app: &App, w: &str) -> Value {
    let Some(k) = kept(app, w) else { return Value::Null };
    let (st, at) = now_state(app, w, &k);
    // An address of either side's goes by that side's name.
    let sides: Vec<(BTreeMap<String, Option<(String, String)>>, String)> = [Some(w), k.origin.as_deref()].into_iter().flatten().filter_map(|w| works::author_of(app, w)).filter_map(|r| Some((identity::ledgers(app, &r), identity::kept(app, &r)?.0.name?))).collect();
    let name = |r: &str| identity::kept(app, r).and_then(|x| x.0.name.clone().or_else(|| crate::works::author_json(app, r)["name"].as_str().map(str::to_string))).or_else(|| sides.iter().find(|s| s.0.contains_key(r)).map(|s| s.1.clone()));
    let until = k.hops.iter().filter_map(|h| h.to).min();
    // The next moment the clock alone changes the answer.
    let next = k.hops.iter().flat_map(|h| [h.from, h.to.map(|t| t + 1), h.to.map(|t| t - WEEK + 1)]).flatten().filter(|t| *t > now()).min();
    json!({"state": st, "hop": at, "until": until, "next": next, "origin": k.origin, "unread": k.failed, "checked": k.checked, "added": k.at, "stale": k.checked.is_none_or(|c| now() - c > 2 * 86400),
        "hops": k.hops.iter().map(|h| json!({"id": h.id, "issuer": h.issuer, "issuerName": name(&h.issuer), "grantee": h.grantee, "granteeName": name(&h.grantee), "scope": h.scope, "terms": h.terms, "termsName": h.terms.as_ref().and_then(|t| k.terms[t][0].as_str()), "termsText": h.terms.as_ref().and_then(|t| k.terms[t][1].as_str()), "from": h.from, "to": h.to, "anchored": h.anchored, "stand": h.stand, "revokedAt": h.revoked_at, "partial": h.partial})).collect::<Vec<_>>()})
}

fn files(v: &[String]) -> Api<Vec<Vec<u8>>> { v.iter().take(12).map(|f| base64::engine::general_purpose::STANDARD.decode(f).map_err(|_| err::form("file"))).collect() }
fn pack(pile: &BTreeMap<String, Vec<u8>>) -> Vec<u8> { json!(pile.values().map(|v| base64::engine::general_purpose::STANDARD.encode(v)).collect::<Vec<_>>()).to_string().into_bytes() }
fn unpack(b: &[u8]) -> BTreeMap<String, Vec<u8>> { serde_json::from_slice::<Vec<String>>(b).unwrap_or_default().iter().filter_map(|x| base64::engine::general_purpose::STANDARD.decode(x).ok()).map(|x| (doc::doc_id(&x), x)).collect() }

#[derive(Deserialize)]
pub struct SetGrant { files: Vec<String>, origin: String, #[serde(default)] dry: bool }
/// Takes what the derived work's author hands in. Kept: the grants, the entries that show who
/// their issuers are, and the terms. Never kept: an original, or entries about anything else.
pub async fn set_grant(State(app): S, Me(a): Me, Path(w): Path<String>, Json(r): Json<SetGrant>) -> Api<Json<Value>> {
    limit(&app, &a, "grant", 12)?;
    if !works::is_author(&app, &a, &w) { return Err(err::forbidden("not the author")) }
    let from = app.db.run(|c| c.query_row("SELECT 1 FROM links WHERE kind='from' AND work=? AND other=?", [&w, &r.origin], |_| Ok(())).optional())?.is_some();
    if !from { return Err(err::coded(409, "E_ORIGIN")) }
    let mut b = take(&files(&r.files)?)?;
    let chain = line(&b)?;
    let named: HashSet<String> = chain.iter().filter_map(|h| text(h, "history")).collect();
    let ids: HashSet<String> = chain.iter().map(|h| h.id_hex()).collect();
    let before = b.pile.len();
    b.pile.retain(|id, x| doc::accept(x).is_ok_and(|e| match kind(&e).as_str() { "grant" => ids.contains(id), "history" => named.contains(id), "genesis" | "succession" | "migration" => true, _ => false }));
    let hops = check(&app, &b).await.map_err(|e| err::unread(e.to_string()))?;
    let k = Kept { badge: String::new(), pile: vec![], origin: Some(r.origin.clone()), hops: hops.clone(), terms: json!(b.terms), at: now(), checked: Some(now()), by: a.clone(), state: String::new(), failed: None };
    let (st, at) = now_state(&app, &w, &k);
    if r.dry { return Ok(Json(json!({"state": st, "hop": at, "hops": hops, "originals": b.originals, "extra": before - b.pile.len()}))) }
    // What can never become right is not put on the page.
    if ["not-author", "broken", "other-issuer", "other-work"].contains(&st) { return Err(ApiError::new(422, "E_GRANT", st)) }
    let badge = chain.iter().map(|h| base64::engine::general_purpose::STANDARD.encode(h.bytes())).collect::<Vec<_>>().join(".");
    let facts = json!({"hops": hops, "terms": b.terms, "root": b.root});
    app.db.tx(|c| -> rusqlite::Result<()> {
        c.execute("INSERT OR REPLACE INTO grants(work,badge,package,origin,facts,state,by_account,at,checked_at,read_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8,?8)", params![w, badge, pack(&b.pile), r.origin, facts.to_string(), st, a, now()])?;
        c.execute("DELETE FROM grant_watch WHERE work=?", [&w])?;
        for h in &hops { for x in [h.id.clone(), topic(&h.issuer)] { c.execute("INSERT OR IGNORE INTO grant_watch VALUES(?,?)", params![x, w])?; } }
        Ok(())
    })?;
    said(&app, &w, Some(&r.origin));
    if let Some(root) = works::author_of(&app, &r.origin) { for h in identity::kept(&app, &root).map(|x| x.0.here).unwrap_or_default() { if h != a { notice(&app, &h, "grant-shown", json!({"from": a, "work": w})) } } }
    Ok(Json(grant_json(&app, &w)))
}
fn said(app: &App, w: &str, o: Option<&str>) { app.bus.say(format!("work:{w}"), "work", json!({"id": w})); if let Some(o) = o { app.bus.say(format!("work:{o}"), "work", json!({"id": o})) } }
pub async fn drop_grant(State(app): S, Me(a): Me, Path(w): Path<String>) -> Api<Json<Value>> {
    if !works::is_author(&app, &a, &w) { return Err(err::forbidden("not the author")) }
    let o: Option<Option<String>> = app.db.run(|c| c.query_row("DELETE FROM grants WHERE work=? RETURNING origin", [&w], |r| r.get(0)).optional())?;
    app.db.run(|c| c.execute("DELETE FROM grant_watch WHERE work=?", [&w]))?;
    said(&app, &w, o.flatten().as_deref());
    Ok(Json(json!({})))
}

/// Reads one kept authorization again and tells whoever is looking.
async fn again(app: &App, w: &str) {
    let Some(k) = kept(app, w) else { return };
    let mut b = Bundle { pile: unpack(&k.pile), ..Default::default() };
    for x in k.badge.split('.') { if let Ok(x) = base64::engine::general_purpose::STANDARD.decode(x) { let id = doc::doc_id(&x); b.last = Some(id.clone()); b.hops.insert(id, x); } }
    let f: Value = app.db.run(|c| c.query_row("SELECT facts FROM grants WHERE work=?", [w], |r| r.get::<_, String>(0))).ok().and_then(|f| serde_json::from_str(&f).ok()).unwrap_or_default();
    b.root = serde_json::from_value(f["root"].clone()).ok();
    match check(app, &b).await {
        Ok(h) => { let _ = app.db.run(|c| c.execute("UPDATE grants SET facts=?, checked_at=?, read_at=?, failed_at=NULL WHERE work=?", params![json!({"hops": h, "terms": f["terms"], "root": f["root"]}).to_string(), now(), now(), w])); }
        Err(e) => { tracing::info!("grant of {w}: {e:#}"); let _ = app.db.run(|c| c.execute("UPDATE grants SET read_at=?1, failed_at=coalesce(failed_at,?1) WHERE work=?2", params![now(), w])); if k.failed.is_none() { said(app, w, k.origin.as_deref()) } return }
    }
    if k.failed.is_some() { said(app, w, k.origin.as_deref()) }
    settle(app, w);
}
/// Says so when the state is not what it was.
fn settle(app: &App, w: &str) {
    let Some(k) = kept(app, w) else { return };
    let (st, _) = now_state(app, w, &k);
    if st == k.state { return }
    let _ = app.db.run(|c| c.execute("UPDATE grants SET state=? WHERE work=?", [st, w]));
    said(app, w, k.origin.as_deref());
    if ["revoked", "upstream", "expired", "soon"].contains(&st) {
        let mut to = BTreeSet::from([k.by.clone()]);
        if let Some(r) = k.origin.as_deref().and_then(|o| works::author_of(app, o)) { to.extend(identity::kept(app, &r).map(|x| x.0.here).unwrap_or_default()) }
        for t in to { notice(app, &t, "grant", json!({"work": w, "state": st})) }
    }
}
/// Wakes when a registry writes something about an authorization or a record on a page, looks at
/// the clock every few seconds, and reads everything again once a day.
pub async fn watch(app: Arc<App>) {
    let mut tick = 0u32;
    loop {
        let woke = tokio::time::timeout(Duration::from_secs(5), app.grants_wake.notified()).await.is_ok();
        let hits: Vec<String> = app.grants_hits.lock().unwrap().drain().collect();
        let mut todo: BTreeSet<String> = BTreeSet::new();
        if woke || !hits.is_empty() { for h in hits { let v: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT work FROM grant_watch WHERE entry=?")?; let r = s.query_map([&h], |r| r.get(0))?.collect(); r }).unwrap_or_default(); todo.extend(v) } }
        let t = now();
        let old: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT work FROM grants WHERE coalesce(read_at,0)<?1 OR ((state IN ('unknown','waiting') OR failed_at IS NOT NULL) AND coalesce(read_at,0)<?2) LIMIT 10")?; let r = s.query_map([t - 86400, t - 15], |r| r.get(0))?.collect(); r }).unwrap_or_default();
        todo.extend(old);
        for w in &todo { again(&app, w).await; record_again(&app, w).await; }
        tick += 1;
        if tick.is_multiple_of(2) || woke { let all: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT work FROM grants")?; let r = s.query_map([], |r| r.get(0))?.collect(); r }).unwrap_or_default(); for w in all { settle(&app, &w) } }
        let waiting: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT DISTINCT work FROM records WHERE state<>'ok' AND coalesce(checked_at,0)<? LIMIT 10")?; let r = s.query_map([t - 15], |r| r.get(0))?.collect(); r }).unwrap_or_default();
        for w in waiting { record_again(&app, &w).await }
    }
}

// ---------- the records of a work's source file

/// So many versions of one work, and so many to a page.
const VERSIONS: usize = 100;
const PAGE: i64 = 20;
struct Rec { id: String, stretch: u8, seq: u64, content: String, note: Option<String>, whole: bool, by: String }
/// The format an entry is written in. An address that went from the first to the second began to
/// number its entries anew, so the two are stretches of one ledger, the first before the second.
fn stretch(e: &Accepted) -> u8 { match e { Accepted::V1(_) => 1, Accepted::V2(_) => 2 } }
fn seq(e: &Accepted) -> u64 { match e { Accepted::V1(e) => e.seq, Accepted::V2(e) => e.seq } }
fn many(v: &[String]) -> Api<Vec<Vec<u8>>> { if v.is_empty() || v.len() > VERSIONS { return Err(err::form("files")) } v.iter().map(|f| base64::engine::general_purpose::STANDARD.decode(f).map_err(|_| err::form("file"))).collect() }
/// The records in the files handed in: record files, authorization files that carry some, or
/// entries themselves. An original that came along is not kept.
fn found(files: Vec<Vec<u8>>) -> Api<Vec<Rec>> {
    let mut pile: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for raw in files {
        if raw.starts_with(b"zikaron-kit-file/1") {
            let en = kit::parse_one_file(&raw).map_err(|_| err::coded(422, "E_PACKAGE"))?;
            if !matches!(kit::verify_kit(&en), kit::KitVerdict::Ok { .. }) { return Err(err::coded(422, "E_PACKAGE")) }
            for (p, x) in &en { if p.starts_with("entries/") { if let Ok(e) = doc::accept(x) { pile.insert(e.id_hex(), x.clone()); } } }
        } else {
            let s = raw.iter().position(|c| *c == b'{').map(|i| raw[i..].to_vec()).unwrap_or_default();
            let s: Vec<u8> = String::from_utf8_lossy(&s).trim_end().as_bytes().to_vec();
            let e = doc::accept(&s).map_err(|_| err::coded(422, "E_NOT_RECORD"))?;
            pile.insert(e.id_hex(), s);
        }
    }
    let mut v: Vec<Rec> = pile.values().filter_map(|x| doc::accept(x).ok()).filter(|e| kind(e) == "history").filter_map(|e| Some(Rec { id: e.id_hex(), stretch: stretch(&e), seq: seq(&e), by: signer(&e), content: text(&e, "content")?, note: text(&e, "note_md").map(|n| crate::resolve::clean(&n, 100)), whole: e.body().member("mode").and_then(|m| m.member("mark")).and_then(Z::as_str) == Some("bytes-sha256/1") })).collect();
    if v.is_empty() { return Err(err::coded(422, "E_NOT_RECORD")) }
    v.sort_by_key(|x| x.seq);
    Ok(v)
}
/// Those of them that stand in the identity's own ledger or in one of an address it names: a
/// person may keep a ledger apart for one kind of work.
async fn own_only(app: &Arc<App>, root: &str, v: Vec<Rec>) -> Api<(Vec<Rec>, Vec<String>)> {
    let known = |v: &[Rec]| { let l = identity::ledgers(app, root); v.iter().any(|x| l.contains_key(&x.by)) };
    if !known(&v) {
        // An address named a moment ago, or a ledger whose key has changed since.
        let a = identity::at_most(app, root, 5).await.map_err(|e| err::unread(e.to_string()))?;
        if !known(&v) { for x in a.linked.iter().map(|l| &l.1).collect::<BTreeSet<_>>().into_iter().take(12) { let _ = identity::at_most(app, x, 3600).await; if known(&v) { break } } }
    }
    let l = identity::ledgers(app, root);
    let v: Vec<Rec> = v.into_iter().filter(|x| l.contains_key(&x.by)).collect();
    if v.is_empty() { return Err(err::coded(422, "E_OTHER_ROOT")) }
    Ok((v, l.into_keys().collect()))
}
#[derive(Deserialize)]
pub struct Look { files: Vec<String> }
/// What is in the files, for the author to choose from. Nothing is kept.
pub async fn look(State(app): S, Me(a): Me, Json(r): Json<Look>) -> Api<Json<Value>> {
    limit(&app, &a, "grant", 12)?;
    let root = identity::root_of(&app, &a).ok_or_else(|| err::coded(403, "E_NOT_AUTHOR"))?;
    let (v, _) = own_only(&app, &root, found(many(&r.files)?)?).await?;
    let own = identity::ledgers(&app, &root);
    let mut v = ordered(v, |x| (format!("{}/{}", own.get(&x.by).cloned().flatten().map(|l| l.1).unwrap_or_default(), x.stretch), x.seq as i64, None));
    v.reverse();
    Ok(Json(json!({"most": VERSIONS, "records": v.iter().map(|x| json!({"entry": x.id, "seq": x.seq, "content": x.content, "note": x.note, "ledger": own.get(&x.by).cloned().flatten().map(|l| l.0)})).collect::<Vec<_>>()})))
}
#[derive(Deserialize)]
pub struct Chosen { entry: String, #[serde(default)] label: String }
#[derive(Deserialize)]
pub struct AddRecords { files: Vec<String>, entries: Vec<Chosen> }
fn label(s: &str) -> String { crate::resolve::clean(s, 60) }
/// The author ties records of the source file to a work, one to each version, when it is put up or
/// at any time after.
pub async fn add_records(State(app): S, Me(a): Me, Path(w): Path<String>, Json(r): Json<AddRecords>) -> Api<Json<Value>> {
    limit(&app, &a, "grant", 12)?;
    if !works::is_author(&app, &a, &w) { return Err(err::forbidden("not the author")) }
    let root = works::author_of(&app, &w).ok_or_else(|| err::missing("author"))?;
    let (all, keys) = own_only(&app, &root, found(many(&r.files)?)?).await?;
    let mut v = vec![];
    for c in &r.entries { v.push((all.iter().find(|x| x.id == c.entry).ok_or_else(|| err::missing("record"))?, label(&c.label))) }
    if v.is_empty() { return Err(err::form("entries")) }
    app.db.tx(|c| -> Api<()> {
        for (x, l) in &v {
            let facts = json!({"note": x.note, "whole": x.whole, "keys": keys, "by": x.by, "stretch": x.stretch});
            c.execute("INSERT OR IGNORE INTO records(work,root,entry,seq,content,label,state,facts,at) VALUES(?,?,?,?,?,?,'waiting',?,?)", params![w, root, x.id, x.seq as i64, x.content, l, facts.to_string(), now()])?;
            c.execute("INSERT OR IGNORE INTO grant_watch VALUES(?,?)", params![x.id, w])?;
        }
        let n: i64 = c.query_row("SELECT count(*) FROM records WHERE work=?", [&w], |r| r.get(0))?;
        if n > VERSIONS as i64 { return Err(err::coded(409, "E_RECORDS_FULL")) }
        Ok(())
    })?;
    // They are read from the chain while the author waits; what takes longer goes on by itself.
    let (x, y) = (app.clone(), w.clone());
    let _ = tokio::time::timeout(Duration::from_secs(8), tokio::spawn(async move { record_again(&x, &y).await })).await;
    after(&app, &w);
    Ok(Json(json!({"records": records_brief(&app, &w)})))
}
fn derived(app: &App, w: &str) -> Vec<String> { app.db.run(|c| { let mut s = c.prepare("SELECT work FROM grants WHERE origin=?")?; let r = s.query_map([w], |r| r.get(0))?.collect(); r }).unwrap_or_default() }
fn after(app: &App, w: &str) { for d in derived(app, w) { settle(app, &d) } said(app, w, None) }
/// Asks the chain once more for the records of a work that are not settled.
async fn record_again(app: &App, w: &str) {
    let v: Vec<(String, Value, String)> = app.db.run(|c| { let mut s = c.prepare("SELECT entry,facts,state FROM records WHERE work=? AND state<>'ok'")?; let r = s.query_map([w], |r| Ok((r.get(0)?, serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or_default(), r.get(2)?)))?.collect(); r }).unwrap_or_default();
    if v.is_empty() { return }
    let keys: BTreeSet<String> = v.iter().flat_map(|x| x.1["keys"].as_array().cloned().unwrap_or_default()).filter_map(|k| k.as_str().map(str::to_string)).collect();
    let ids: BTreeSet<String> = v.iter().map(|x| x.0.clone()).collect();
    let got = async { let h = heads(app).await?; anchors(app, &h, &keys, &ids).await }.await;
    let mut changed = false;
    let mut told = vec![];
    for (id, mut f, was) in v {
        let (st, time) = match &got {
            Ok((an, _)) => match an.iter().filter(|a| a["verdict"] == "counted" && a["hash"] == id.as_str()).min_by_key(|a| a["blockTimestamp"].as_i64()) { Some(a) => { f["tx"] = a["tx"].clone(); f["chain"] = a["chainId"].clone(); ("ok", a["blockTimestamp"].as_i64()) } None => ("waiting", None) },
            Err(_) => ("unknown", None),
        };
        changed |= was != st;
        told.push((id, st, f.to_string(), time));
    }
    // All at once: a page never sees half of them.
    let _ = app.db.tx(|c| -> rusqlite::Result<()> { for (id, st, f, time) in &told { c.execute("UPDATE records SET state=?, facts=?, time=?, checked_at=? WHERE work=? AND entry=?", params![st, f, time, now(), w, id])?; } Ok(()) });
    if changed { said(app, w, None) }
}
/// Oldest first. Within one stretch of a ledger the entries' own numbers say which came first, and they are
/// known before the chain has been asked, so the order stays when the answer comes. Between two
/// stretches the moments on the chain decide, as far as they are known. `x`: stretch, number, moment.
fn ordered<T>(mut v: Vec<T>, x: impl Fn(&T) -> (String, i64, Option<i64>)) -> Vec<T> {
    v.sort_by_key(|r| { let k = x(r); (k.0, k.1) });
    let mut at: Vec<i64> = vec![];
    for i in 0..v.len() {
        let (l, _, t) = x(&v[i]);
        let before = (i > 0 && x(&v[i - 1]).0 == l).then(|| at[i - 1]);
        let next = v[i..].iter().map(&x).take_while(|y| y.0 == l).find_map(|y| y.2);
        at.push(t.or(before).or(next).unwrap_or(i64::MAX).max(before.unwrap_or(i64::MIN)));
    }
    let mut v: Vec<(i64, T)> = at.into_iter().zip(v).collect();
    v.sort_by_key(|y| y.0);
    v.into_iter().map(|y| y.1).collect()
}
fn rows(app: &App, w: &str) -> Vec<Value> {
    let Some(root) = works::author_of(app, w) else { return vec![] };
    let own = identity::ledgers(app, &root);
    let v = app.db.run(|c| { let mut s = c.prepare(&format!("SELECT entry,seq,content,label,state,facts,time FROM records WHERE work=? AND root=? ORDER BY at, entry"))?; let r: rusqlite::Result<Vec<Value>> = s.query_map([w, &root], |r| { let f: Value = serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(); let l: String = r.get(3)?; Ok(json!({"entry": r.get::<_, String>(0)?, "seq": r.get::<_, i64>(1)?, "content": r.get::<_, String>(2)?, "label": if l.is_empty() { f["note"].clone() } else { json!(l) }, "state": r.get::<_, String>(4)?, "whole": f["whole"], "at": r.get::<_, Option<i64>>(6)?, "tx": f["tx"], "chain": f["chain"], "by": f["by"], "stretch": f["stretch"]})) })?.collect(); r }).unwrap_or_default()
        // A record in the ledger of an address the identity has let go of is no longer the author's.
        .into_iter().filter_map(|mut x| { let l = match x["by"].as_str() { None => None, Some(k) => own.get(k)?.clone() }; x["ledger"] = l.map_or(Value::Null, |(r, a)| json!({"role": r, "address": a})); Some(x) }).collect::<Vec<_>>();
    // A record counts only while its owner is still the verified author.
    ordered(v, |x| {
        let (seq, at) = (x["seq"].as_i64().unwrap_or(0), x["at"].as_i64());
        // Added before the stretch was written down: the moment stands before the number.
        (format!("{}/{}", x["ledger"]["address"].as_str().unwrap_or(""), x["stretch"].as_i64().unwrap_or(0)), if x["stretch"].is_null() { at.map_or(seq, |t| t * 1_000_000 + seq) } else { seq }, at)
    }).into_iter().enumerate().map(|(i, mut x): (usize, Value)| { x["n"] = json!(i + 1); x }).collect()
}
/// How many there are, how many are borne out by the chain, and the latest of them.
pub fn records_brief(app: &App, w: &str) -> Value {
    let v = rows(app, w);
    if v.is_empty() { return Value::Null }
    let ok = v.iter().filter(|x| x["state"] == "ok").count();
    json!({"count": v.len(), "ok": ok, "unknown": v.iter().any(|x| x["state"] == "unknown"), "last": v.iter().rev().find(|x| x["state"] == "ok").or(v.last())})
}
#[derive(Deserialize)]
pub struct Leaf { page: Option<i64> }
/// One page of them, the newest version first; and the fingerprints of all, for a reader to hold a
/// file against in their own browser.
pub async fn records(State(app): S, crate::web::Maybe(me): crate::web::Maybe, Path(w): Path<String>, axum::extract::Query(q): axum::extract::Query<Leaf>) -> Api<Json<Value>> {
    let t = works::title(&app, &w).ok_or_else(|| err::missing("work"))?;
    let mut v = rows(&app, &w);
    let prints: Vec<Value> = v.iter().map(|x| json!([x["n"], x["content"], x["whole"], x["state"]])).collect();
    v.reverse();
    let (n, pages) = (v.len(), (v.len() as i64 + PAGE - 1) / PAGE);
    let p = q.page.unwrap_or(1).clamp(1, pages.max(1));
    let list: Vec<Value> = v.into_iter().skip(((p - 1) * PAGE) as usize).take(PAGE as usize).collect();
    Ok(Json(json!({"title": t, "root": works::author_of(&app, &w), "mine": me.is_some_and(|m| works::is_author(&app, &m, &w)), "count": n, "most": VERSIONS, "page": p, "pages": pages, "records": list, "prints": prints})))
}
#[derive(Deserialize)]
pub struct Named { label: String }
pub async fn name_record(State(app): S, Me(a): Me, Path((w, id)): Path<(String, String)>, Json(q): Json<Named>) -> Api<Json<Value>> {
    if !works::is_author(&app, &a, &w) { return Err(err::forbidden("not the author")) }
    if app.db.run(|c| c.execute("UPDATE records SET label=? WHERE work=? AND entry=?", params![label(&q.label), w, id]))? == 0 { return Err(err::missing("record")) }
    said(&app, &w, None);
    Ok(Json(json!({})))
}
pub async fn drop_record(State(app): S, Me(a): Me, Path((w, id)): Path<(String, String)>) -> Api<Json<Value>> {
    if !works::is_author(&app, &a, &w) { return Err(err::forbidden("not the author")) }
    app.db.run(|c| c.execute("DELETE FROM records WHERE work=? AND entry=?", [&w, &id]))?;
    after(&app, &w);
    Ok(Json(json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn h(issuer: &str, grantee: &str) -> Hop { Hop { issuer: issuer.into(), grantee: grantee.into(), work: "w".into(), stand: "ok".into(), from: Some(100), to: Some(10_000_000), ..Default::default() } }
    fn o() -> Origin { Origin::Author(vec!["a".into(), "a2".into()], vec!["v".into(), "w".into()]) }
    #[test]
    fn records_keep_their_order_when_the_chain_answers() {
        let o = |v: &[(&str, i64, Option<i64>)]| ordered(v.to_vec(), |x| (x.0.to_string(), x.1, x.2)).iter().map(|x| format!("{}{}", x.0, x.1)).collect::<Vec<_>>().join(" ");
        assert_eq!(o(&[("a", 9, None), ("a", 5, None), ("a", 12, None)]), "a5 a9 a12");
        assert_eq!(o(&[("a", 9, Some(900)), ("a", 5, None), ("a", 12, None)]), "a5 a9 a12");
        assert_eq!(o(&[("a", 9, Some(500)), ("a", 5, Some(700)), ("a", 12, Some(800))]), "a5 a9 a12");
        // One address, two formats, each numbered from its own beginning.
        assert_eq!(o(&[("a/2", 76, None), ("a/1", 76, None), ("a/2", 5, None), ("a/1", 9, None)]), "a/19 a/176 a/25 a/276");
        assert_eq!(o(&[("a/2", 76, Some(300)), ("a/1", 76, Some(200)), ("a/2", 5, None), ("a/1", 9, Some(100))]), "a/19 a/176 a/25 a/276");
        assert_eq!(o(&[("a", 1, Some(100)), ("a", 2, Some(300)), ("b", 1, Some(200)), ("b", 2, None)]), "a1 b1 b2 a2");
    }
    #[test]
    fn states() {
        let v = vec![h("a", "b"), h("b", "c")];
        assert_eq!(state(&v, &["c".to_string()], o(), 1000).0, "ok");
        assert_eq!(state(&v, &["x".to_string()], o(), 1000).0, "not-author");
        assert_eq!(state(&[h("a2", "b2")], &["b".to_string(), "b2".to_string()], o(), 1000).0, "ok");
        assert_eq!(state(&v, &["c".to_string()], Origin::Author(vec!["z".into()], vec![]), 1000).0, "other-issuer");
        assert_eq!(state(&v, &["c".to_string()], Origin::Author(vec!["a".into()], vec![]), 1000).0, "no-record");
        assert_eq!(state(&v, &["c".to_string()], Origin::Author(vec!["a".into()], vec!["y".into()]), 1000).0, "other-work");
        assert_eq!(state(&v, &["c".to_string()], o(), 50).0, "early");
        assert_eq!(state(&v, &["c".to_string()], o(), 10_000_000 - 100).0, "soon");
        assert_eq!(state(&v, &["c".to_string()], o(), 10_000_001).0, "upstream");
        let mut x = v.clone(); x[0].to = None; assert_eq!(state(&x, &["c".to_string()], o(), 10_000_001), ("expired", Some(1)));
        let mut x = v.clone(); x[0].stand = "revoked".into(); assert_eq!(state(&x, &["c".to_string()], o(), 1000), ("upstream", Some(0)));
        let mut x = v.clone(); x[1].stand = "revoked".into(); assert_eq!(state(&x, &["c".to_string()], o(), 1000), ("revoked", Some(1)));
        let mut x = v.clone(); x[1].stand = "waiting".into(); assert_eq!(state(&x, &["c".to_string()], o(), 1000).0, "waiting");
        let mut x = v; x[0].stand = "broken".into(); assert_eq!(state(&x, &["c".to_string()], o(), 1000).0, "broken");
    }
}
