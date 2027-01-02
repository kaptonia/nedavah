//! Zikaron identities, read from chain.
//!
//! What an identity says of itself (which accounts and addresses are its own) is a table that
//! the frozen law code computes; this file only fetches the chain facts it needs. The other
//! half, the marker on the platform's page, is read by `bindings`.
use futures_util::stream::{self, StreamExt, TryStreamExt};
use crate::db::now;
use crate::resolve::canonical;
use crate::App;
use akhuzan_market::crypto::{hex_decode, hex_encode, sha256};
use anyhow::{anyhow, bail, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

pub const ANCHORED: &str = "0xee1610244dfc4b116b1433dd4459fd7b1d3d2bf737a05fc3f6d8f173005d7147";
pub const ACCEDED: &str = "0x4486eef2c3fe5c17b0589612262282787f2bacad99bd69d32652ef1d95c0b6b4";
/// The role an account on this site carries in its identity's table: the site account and the
/// identity then name each other.
pub const ROLE_HERE: &str = "nedavah";
pub const ROLE_PAY: &str = "payout";
pub const ROLE_SHOP: &str = "eravon-seller";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Author {
    pub root: String,
    /// The name it gave itself. Anyone may take any name.
    pub name: Option<String>,
    pub payout: Option<Payout>,
    pub accounts: Vec<Account>,
    /// Site accounts it named as its own.
    pub here: Vec<String>,
    pub shops: Vec<String>,
    /// Addresses it named as holding a seat in a company or managing one, with the role.
    #[serde(default)]
    pub seats: Vec<(String, String)>,
    /// Every address it names as its own now, with the role: each has signed that it may.
    #[serde(default)]
    pub linked: Vec<(String, String)>,
    /// The identity moved to this one, and both say so.
    pub moved: Option<String>,
    /// Keys that have signed for it, first to last.
    pub keys: Vec<String>,
    pub since: Option<i64>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Payout { pub address: String, pub since: i64, /// Whether another address stood here before this one.
    #[serde(default)] pub changed: bool }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub platform: String,
    /// As written on chain.
    pub written: String,
    /// As compared.
    pub handle: String,
    pub since: i64,
}

pub fn q(v: &Value, k: &str) -> Option<u64> { v.get(k)?.as_str().and_then(|s| u64::from_str_radix(s.strip_prefix("0x")?, 16).ok()) }
fn low(v: &Value, k: &str) -> Option<String> { v.get(k)?.as_str().map(str::to_lowercase) }
pub fn topic(a: &str) -> String { format!("0x{:0>64}", a.trim_start_matches("0x")) }
pub fn addr(t: &str) -> String { format!("0x{}", &t[t.len().saturating_sub(40)..].to_lowercase()) }
pub fn is_root(r: &str) -> bool { r.len() == 42 && r.starts_with("0x") && r[2..].bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) }

struct Seen { chain: usize, to: u64 }

/// Reads an identity's table from every chain. All chains are read up to the same moment, so
/// one that does not answer fails the reading: a table with a hole in it is not shown as whole.
pub async fn read(app: &App, root: &str) -> Result<(Value, i64)> {
    let mut heads = Vec::new();
    for c in &app.chains { heads.push(c.rpc.call_once("eth_getBlockByNumber", json!(["latest", false])).await?); }
    let moment = heads.iter().map(|h| q(h, "timestamp").unwrap_or(0)).min().unwrap_or(0).saturating_sub(1);
    let mut seen = Vec::new();
    for (i, h) in heads.iter().enumerate() {
        let head = q(h, "number").ok_or_else(|| anyhow!("a head without a number"))?;
        seen.push(Seen { chain: i, to: last_at(app, i, head, q(h, "timestamp").unwrap_or(0), moment).await? });
    }
    let (mut chains, mut accessions, mut keys) = (Vec::new(), Vec::new(), BTreeSet::from([root.to_string()]));
    for s in &seen {
        let c = &app.chains[s.chain];
        let mut regs = vec![c.cfg.registry.clone(), c.cfg.revocation.clone()];
        regs.sort();
        chains.push(json!({"chainId": c.cfg.id, "fromBlock": c.cfg.registry_from, "toBlock": s.to, "registries": regs, "book": c.cfg.book, "bookFromBlock": c.cfg.book_from}));
        if s.to < c.cfg.book_from { continue }
        for l in c.logs.logs(&c.rpc, &json!({"address": c.cfg.book, "topics": [ACCEDED, null, null, topic(root)]}), c.cfg.book_from, s.to).await? {
            let t: Vec<&str> = l["topics"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if t.len() != 4 { continue }
            let block = q(&l, "blockNumber").unwrap_or(0);
            keys.insert(addr(t[2]));
            accessions.push(json!({"chainId": c.cfg.id, "blockNumber": block, "blockTimestamp": time_of(app, s.chain, block).await?, "txIndex": q(&l, "transactionIndex").unwrap_or(0), "logIndex": q(&l, "logIndex").unwrap_or(0), "tx": low(&l, "transactionHash"), "holder": addr(t[1]), "to": addr(t[2]), "root": addr(t[3])}));
        }
    }
    let (mut anchors, mut pile) = (Vec::new(), Vec::new());
    for s in &seen {
        let c = &app.chains[s.chain];
        if s.to < c.cfg.registry_from { continue }
        let who: Vec<String> = keys.iter().map(|k| topic(k)).collect();
        let ls = c.logs.logs(&c.rpc, &json!({"address": [c.cfg.registry, c.cfg.revocation], "topics": [ANCHORED, who]}), c.cfg.registry_from, s.to).await?;
        // Several at once: an identity may have hundreds of anchors, each of four questions.
        let found: Vec<Option<Anchor>> = stream::iter(ls).map(|l| async move {
            let t: Vec<&str> = l["topics"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if t.len() != 3 || l["data"].as_str().is_some_and(|d| d != "0x") { return Ok(None) }
            anchor(app, s.chain, &l, &addr(t[1]), &t[2].to_lowercase()).await
        }).buffered(6).try_collect().await?;
        for a in found.into_iter().flatten() {
            anchors.push(json!({"chainId": c.cfg.id, "blockNumber": a.block, "blockTimestamp": a.time, "tx": a.tx, "sender": a.sender, "hash": a.hash, "verdict": a.verdict}));
            if let Some(e) = a.entry { pile.push(format!("0x{}", hex_encode(&e))) }
        }
    }
    pile.sort();
    pile.dedup();
    let input = json!({"root": root, "chains": chains, "anchors": anchors, "accessions": accessions, "pile": pile});
    let table = zikaron_face::reading::table_of(input.to_string().as_bytes()).map_err(|_| anyhow!("the law code refused the reading of {root}"))?;
    let bytes = zikaron::json::canon_bytes(&table);
    Ok((serde_json::from_slice(&bytes)?, moment as i64))
}

/// The last block at or before `moment`.
async fn last_at(app: &App, i: usize, head: u64, head_time: u64, moment: u64) -> Result<u64> {
    if head_time <= moment { return Ok(head) }
    let rpc = &app.chains[i].rpc;
    let (mut hi, mut step) = (head, 1u64);
    let mut lo = loop {
        let at = hi.saturating_sub(step);
        if rpc.block_time(at).await? as u64 <= moment { break at }
        if at == 0 { bail!("no block by {moment}") }
        hi = at;
        step *= 2;
    };
    while hi - lo > 1 { let mid = lo + (hi - lo) / 2; if rpc.block_time(mid).await? as u64 <= moment { lo = mid } else { hi = mid } }
    Ok(lo)
}
async fn time_of(app: &App, i: usize, block: u64) -> Result<i64> {
    let c = &app.chains[i];
    if let Some(t) = c.times.lock().unwrap().get(&block) { return Ok(*t) }
    let t = c.rpc.block_time(block).await?;
    c.times.lock().unwrap().insert(block, t);
    Ok(t)
}

pub struct Anchor { pub block: u64, pub time: i64, pub tx: String, pub sender: String, pub hash: String, pub verdict: String, pub entry: Option<Vec<u8>> }

/// One anchor with everything the law asks of it. Settled facts are kept, so each is fetched
/// once; a block that was replaced is noticed by its hash and fetched again.
pub async fn anchor(app: &App, i: usize, l: &Value, sender: &str, hash: &str) -> Result<Option<Anchor>> {
    let c = &app.chains[i];
    let (Some(tx), Some(block), Some(bh)) = (low(l, "transactionHash"), q(l, "blockNumber"), low(l, "blockHash")) else { return Ok(None) };
    let kept = app.db.run(|d| d.query_row("SELECT block,time,sender,verdict,entry FROM anchors WHERE chain=? AND tx=? AND hash=? AND block_hash=?", params![c.cfg.id as i64, tx, hash, bh],
        |r| Ok(Anchor { block: r.get::<_, i64>(0)? as u64, time: r.get(1)?, tx: tx.clone(), sender: r.get(2)?, hash: hash.into(), verdict: r.get(3)?, entry: r.get(4)? })).optional())?;
    if let Some(a) = kept { return Ok(Some(a)) }
    let t = c.rpc.call("eth_getTransactionByHash", json!([tx])).await?;
    let from = low(&t, "from").ok_or_else(|| anyhow!("{tx}: not found"))?;
    let data = t["input"].as_str().and_then(|x| hex_decode(x.trim_start_matches("0x"))).unwrap_or_default();
    let want = hex_decode(&hash[2..]).unwrap_or_default();
    let named = (0..).map(|n| n * 32).take_while(|o| o + 32 <= data.len()).any(|o| data[o..o + 32] == want[..]) || (0..).map(|n| 4 + n * 32).take_while(|o| o + 32 <= data.len()).any(|o| data[o..o + 32] == want[..]);
    if from != sender || !named { return Ok(None) }
    let (before, at) = tokio::join!(c.rpc.code_at(&from, Some(block.saturating_sub(1))), c.rpc.code_at(&from, Some(block)));
    let verdict = match (&before, &at) { (Ok(a), Ok(b)) if a.is_empty() && b.is_empty() => "counted", (Ok(a), _) if !a.is_empty() => "VOID", (_, Ok(b)) if !b.is_empty() => "VOID", _ => "UNPROVEN" };
    let entry = (data.len() > 36 && data[..4] == zikaron_face::ANCHOR_SELECTOR && sha256(&data[36..])[..] == data[4..36]).then(|| data[36..].to_vec());
    let time = time_of(app, i, block).await?;
    if verdict != "UNPROVEN" {
        app.db.run(|d| d.execute("INSERT OR REPLACE INTO anchors(chain,tx,hash,block,block_hash,time,sender,verdict,entry) VALUES(?,?,?,?,?,?,?,?,?)", params![c.cfg.id as i64, tx, hash, block as i64, bh, time, from, verdict, entry]))?;
    }
    Ok(Some(Anchor { block, time, tx, sender: from, hash: hash.into(), verdict: verdict.into(), entry }))
}

/// The moment a row's open span began, later than any other row's: (time, chain, block, tx).
fn since(f: &Value) -> Option<(i64, i64, i64, String)> {
    let s = f["spans"].as_array()?.iter().rfind(|s| s["until"].is_null())?;
    let m = &s["since"];
    Some((m["blockTimestamp"].as_i64()?, m["chainId"].as_i64()?, m["blockNumber"].as_i64()?, m["tx"].as_str()?.to_string()))
}

/// What the site takes from a table.
pub fn author(root: &str, t: &Value) -> Author {
    let mut a = Author { root: root.into(), name: t["persona"]["name_md"].as_str().map(str::to_string), ..Default::default() };
    a.keys = t["lineage"].as_array().into_iter().flatten().filter_map(|k| k["key"].as_str().map(str::to_string)).collect();
    a.since = t["homes"].as_array().into_iter().flatten().filter_map(|h| h["blockTimestamp"].as_i64()).min();
    let mut pay = None;
    for f in t["faces"].as_array().into_iter().flatten().filter(|f| f["state"] == "bound") {
        if let (Some("key"), Some(r), Some(x)) = (f["kind"].as_str(), f["role"].as_str(), f["address"].as_str()) { a.linked.push((r.to_string(), x.to_string())) }
        let Some(at) = since(f) else { continue };
        match (f["kind"].as_str(), f["role"].as_str()) {
            (Some("account"), _) => {
                let (p, w) = (f["platform"].as_str().unwrap_or(""), f["handle"].as_str().unwrap_or(""));
                if let Some(h) = canonical(p, w) { if !a.accounts.iter().any(|x| x.platform == p && x.handle == h) { a.accounts.push(Account { platform: p.into(), written: w.into(), handle: h, since: at.0 }) } }
            }
            (Some("key"), Some(ROLE_PAY)) => if pay.as_ref().is_none_or(|(b, _)| *b < at) { pay = Some((at, f["address"].as_str().unwrap_or("").to_string())) },
            (Some("key"), Some(ROLE_HERE)) => a.here.extend(f["address"].as_str().map(str::to_string)),
            (Some("key"), Some(r)) if crate::company::ROLES.contains(&r) => a.seats.extend(f["address"].as_str().map(|x| (r.to_string(), x.to_string()))),
            (Some("key"), Some(ROLE_SHOP)) => a.shops.extend(f["address"].as_str().map(str::to_string)),
            _ => {}
        }
    }
    let all = || t["faces"].as_array().into_iter().flatten().filter(|f| f["role"] == ROLE_PAY).filter_map(|f| f["address"].as_str());
    a.payout = pay.map(|(at, address)| { let changed = all().any(|x| x != address); Payout { address, since: at.0, changed } });
    a
}

/// Whose ledgers are this identity's: its own keys, and the addresses it names, each with the keys
/// that came after it as far as they have been read. (key, the address and role it stands under).
pub fn ledgers(app: &App, root: &str) -> BTreeMap<String, Option<(String, String)>> {
    let Some((a, _, _)) = kept(app, root) else { return BTreeMap::from([(root.to_string(), None)]) };
    let mut m = BTreeMap::new();
    for (role, x) in &a.linked {
        for k in kept(app, x).map(|l| l.0.keys).unwrap_or_default().into_iter().chain([x.clone()]) { m.entry(k).or_insert_with(|| Some((role.clone(), x.clone()))); }
    }
    for k in a.keys.iter().cloned().chain([root.to_string()]) { m.insert(k, None); }
    m
}

/// The identity as last read, without asking the chain.
pub fn kept(app: &App, root: &str) -> Option<(Author, i64, Option<String>)> {
    app.db.run(|c| c.query_row("SELECT author_json, read_at, error FROM roots WHERE root=? AND author_json IS NOT NULL", [root], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?))).optional()).ok().flatten()
        .and_then(|(j, at, e)| Some((serde_json::from_str(&j).ok()?, at, e)))
}

/// Reads the identity again and keeps it. When the chain does not answer, what was known stays
/// and the failure is noted beside it.
pub async fn refresh(app: &Arc<App>, root: &str) -> Result<Author> {
    let gate = { let mut m = app.gates.lock().unwrap(); m.entry(root.to_string()).or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))).clone() };
    let _one = gate.lock().await;
    app.db.run(|c| c.execute("INSERT OR IGNORE INTO roots(root,seen_at) VALUES(?,?)", params![root, now()]))?;
    let got = tokio::time::timeout(Duration::from_secs(40), read(app, root)).await.unwrap_or_else(|_| Err(anyhow!("the chain took too long")));
    let (table, moment) = match got {
        Ok(x) => x,
        Err(e) => {
            tracing::warn!("identity {root}: {e:#}");
            app.db.run(|c| c.execute("UPDATE roots SET error=? WHERE root=?", params![format!("{e:#}"), root]))?;
            bail!("{e:#}")
        }
    };
    let unproven = table["unproven"].as_i64().unwrap_or(0) > 0;
    let mut a = author(root, &table);
    if let Some(to) = table["reroot"]["to"].as_str().map(str::to_string) {
        // Moved: only when the new identity says where it came from too.
        if let Ok((next, _)) = read(app, &to).await {
            let joined = next["origin"]["from"].as_str() == Some(root);
            if joined { a.moved = Some(to) }
        }
    }
    let before = kept(app, root);
    if unproven && before.is_some() { bail!("the node lacks old state") }
    let j = serde_json::to_string(&a)?;
    let changed = before.as_ref().and_then(|(b, _, _)| serde_json::to_string(b).ok()).as_deref() != Some(j.as_str());
    app.db.tx(|c| -> Result<()> {
        c.execute("UPDATE roots SET table_json=?, author_json=?, moment=?, read_at=?, error=NULL WHERE root=?", params![table.to_string(), j, moment, now(), root])?;
        for k in &a.keys { c.execute("INSERT OR IGNORE INTO root_keys(key,root) VALUES(?,?)", params![k, root])?; }
        // An account the identity let go of is no longer held against it.
        let mut st = c.prepare("SELECT platform,handle FROM bindings WHERE root=?")?;
        let rows: Vec<(String, String)> = st.query_map([root], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        for (p, h) in rows { if !a.accounts.iter().any(|x| x.platform == p && x.handle == h) { c.execute("DELETE FROM bindings WHERE root=? AND platform=? AND handle=?", params![root, p, h])?; } }
        for x in &a.accounts { c.execute("INSERT INTO bindings(root,platform,handle,state,said_at) VALUES(?1,?2,?3,'waiting',?4) ON CONFLICT(root,platform,handle) DO UPDATE SET said_at=?4", params![root, x.platform, x.handle, x.since])?; }
        Ok(())
    })?;
    if changed { app.bus.say(format!("author:{root}"), "author", json!({"root": root})); crate::bindings::tell_works(app, root); }
    Ok(a)
}

/// The identity, read again when what is kept is older than `age` seconds.
pub async fn at_most(app: &Arc<App>, root: &str, age: i64) -> Result<Author> {
    if let Some((a, at, _)) = kept(app, root) { if now() - at <= age { return Ok(a) } }
    match refresh(app, root).await { Ok(a) => Ok(a), Err(e) => kept(app, root).map(|k| k.0).ok_or(e) }
}

/// The same, for giving out an address to pay to: what was read long ago will not do, since the
/// address may have been changed in the meantime.
pub async fn lately(app: &Arc<App>, root: &str, age: i64, longest: i64) -> Result<Author> {
    if let Some((a, at, _)) = kept(app, root) { if now() - at <= age { return Ok(a) } }
    match refresh(app, root).await { Ok(a) => Ok(a), Err(e) => kept(app, root).filter(|k| now() - k.1 <= longest).map(|k| k.0).ok_or(e) }
}

const BEHIND: u64 = 20;
/// Watches the registries: when a key of an identity we know signs something, or a new key
/// takes office, that identity is read again within seconds.
pub async fn follow(app: Arc<App>, i: usize) {
    let c = &app.chains[i];
    let mut at: Option<u64> = None;
    // The root to read again, when, and up to which block it has to be read.
    let mut again: BTreeMap<String, (i64, u64)> = BTreeMap::new();
    let mut done: BTreeMap<String, u64> = BTreeMap::new();
    loop {
        tokio::time::sleep(Duration::from_millis(c.cfg.poll_ms)).await;
        let Ok(head) = c.rpc.call_once("eth_blockNumber", json!([])).await else { continue };
        let Some(head) = head.as_str().and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok()) else { continue };
        // The index of logs may be some blocks behind the node that says the head: the last ones are
        // asked for again each time, and what was seen in them is not taken twice.
        let from = at.map(|a| (a + 1).saturating_sub(BEHIND)).unwrap_or(head).min(head);
        {
            match c.logs.logs(&c.rpc, &json!({"address": [c.cfg.registry, c.cfg.revocation, c.cfg.book]}), from, head).await {
                Ok(mut ls) => {
                    at = Some(head);
                    done.retain(|_, b| *b + 2 * BEHIND > head);
                    ls.retain(|l| done.insert(format!("{} {}", l["transactionHash"].as_str().unwrap_or(""), l["logIndex"].as_str().unwrap_or("")), q(l, "blockNumber").unwrap_or(head)).is_none());
                    let upto = ls.iter().filter_map(|l| q(l, "blockNumber")).max().unwrap_or(0);
                    let who: BTreeSet<String> = ls.iter().flat_map(|l| l["topics"].as_array().into_iter().flatten().skip(1).filter_map(Value::as_str)).map(addr).collect();
                    for k in &who {
                        let roots = app.db.run(|d| { let mut s = d.prepare("SELECT root FROM root_keys WHERE key=? UNION SELECT root FROM roots WHERE root=?")?; let r = s.query_map([k, k], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>(); r }).unwrap_or_default();
                        // A table is read up to a second before the head, so wait for that second to pass.
                        for r in roots { let e = again.entry(r).or_default(); *e = (now() + 2, e.1.max(upto)); }
                    }
                    if !ls.is_empty() {
                        let mut hits = app.grants_hits.lock().unwrap();
                        hits.extend(ls.iter().flat_map(|l| l["topics"].as_array().into_iter().flatten().skip(1).filter_map(Value::as_str)).map(str::to_lowercase));
                        app.grants_wake.notify_one();
                    }
                }
                Err(e) => tracing::debug!("chain {}: {e:#}", c.cfg.id),
            }
        }
        let due: Vec<String> = again.iter().filter(|(_, t)| t.0 <= now()).map(|(r, _)| r.clone()).collect();
        for r in due {
            let upto = again.remove(&r).map(|x| x.1).unwrap_or(0);
            // Nodes do not all stand at the same block: a reading that stops short of what was seen is made again.
            match refresh(&app, &r).await {
                Err(_) => { again.insert(r.clone(), (now() + 15, upto)); }
                Ok(_) => { let moment: i64 = app.db.run(|d| d.query_row("SELECT coalesce(moment,0) FROM roots WHERE root=?", [&r], |x| x.get(0))).unwrap_or(0); if upto > 0 && time_of(&app, i, upto).await.is_ok_and(|t| t > moment) { again.insert(r.clone(), (now() + 3, upto)); } }
            }
            crate::bindings::check_all(&app, &r, false).await;
        }
    }
}

/// Which identity holds this site account, when both name each other.
pub fn root_of(app: &App, address: &str) -> Option<String> {
    app.db.run(|c| { let mut s = c.prepare("SELECT root, author_json FROM roots WHERE author_json LIKE ?")?; let r = s.query_map([format!("%{address}%")], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>(); r }).ok()?
        .into_iter().filter_map(|(r, j)| serde_json::from_str::<Author>(&j).ok().filter(|a| a.moved.is_none() && a.here.iter().any(|h| h == address)).map(|_| r)).next()
}

/// Text an address signs so that an identity can name it: Zikaron takes the whole line.
pub fn consent_text(root: &str, address: &str, role: &str) -> (String, String) {
    let decl = format!("zikaron.face/1\nroot:{root}\naddress:{address}\nrole:{role}");
    (format!("zikaron.face/1\n0x{}", hex_encode(&sha256(decl.as_bytes()))), format!("zikaron-consent:{root}:{address}:{role}:"))
}

pub type Gates = std::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>;
