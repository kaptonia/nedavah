//! The configuration file.
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub listen: String,
    /// Where the site is reached: scheme, host and port, no trailing slash.
    pub origin: String,
    pub data: PathBuf,
    pub web: PathBuf,
    /// 32 bytes in hex. Seals what the server keeps for itself; never sent anywhere.
    pub secret: String,
    /// A demonstration: test chain, test coins, stand-in platforms allowed.
    #[serde(default)]
    pub sample: bool,
    /// Sample only. A server that answers for made-up platform accounts; what it does not
    /// know is asked of the real platform.
    pub stand_in: Option<String>,
    /// Sample only. The control room that plays Zikaron and the faucet.
    pub control: Option<String>,
    /// Sample only. Seconds this site's clock runs ahead of the world's.
    #[serde(default)]
    pub ahead: i64,
    #[serde(default)]
    pub admins: Vec<String>,
    /// Where payments, subscriptions, identities and companies are: Ethereum mainnet, for now.
    pub chains: Vec<Chain>,
    /// Where shops may be, as on Akhuzan Market: Ethereum, OP Mainnet, Base. None: no shops.
    #[serde(default)]
    pub shops: Vec<ShopChain>,
    pub guild: Guild,
    /// Whether the pages show what companies can do here. Off until Chelek is released; what stands
    /// behind the pages is the same either way.
    #[serde(default)]
    pub companies: bool,
    #[serde(default)]
    pub client_ip_header: Option<String>,
    /// A site for rehearsals on test networks, and on nothing else.
    pub rehearsal: Option<Rehearsal>,
    /// Zikaron's web client, on a host of its own.
    pub zikaron: Option<Client>,
    /// Eravon's web client, for buyers without the app; likewise.
    pub eravon: Option<Client>,
}

/// What a rehearsal site has beside the ordinary one: made-up platform accounts, windows counted in
/// minutes, and an export of its state for whoever holds the token.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rehearsal { pub token: String }
impl std::fmt::Debug for Rehearsal { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str("Rehearsal") } }

/// A web client of the family: files and nothing else. It keeps the reader's keys in the reader's
/// browser, so it stands on a host apart, out of reach of the site's own pages. Until its files are
/// there the host sends people on to the site, and the site does not speak of it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Client {
    pub origin: String,
    pub files: PathBuf,
    /// Where its pages may reach: nodes of the chains, the log index, relays and file servers.
    pub reads: Vec<String>,
}
impl Client {
    pub fn host(&self) -> &str { self.origin.split("://").nth(1).unwrap_or(&self.origin) }
    pub fn there(&self) -> bool { self.files.join("index.html").is_file() }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chain {
    pub id: u64,
    pub name: String,
    pub name_en: String,
    pub rpc: Vec<String>,
    /// Endpoints for eth_getLogs; the ones above when absent.
    #[serde(default)]
    pub logs: Vec<String>,
    pub browser_rpc: Vec<String>,
    #[serde(default)]
    pub explorer: String,
    pub usdc: String,
    pub confirmations: u64,
    #[serde(default = "poll")]
    pub poll_ms: u64,
    /// Zikaron: registry, revocation contract, succession book, and the blocks they start at.
    pub registry: String,
    pub registry_from: u64,
    pub revocation: String,
    pub book: String,
    pub book_from: u64,
    /// The contract for monthly support (contracts/src/Monthly.sol). Without it there is none here.
    #[serde(default)]
    pub monthly: Option<String>,
}
/// One chain of the shops, for the trading kernel.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShopChain {
    pub id: u64,
    pub name: String,
    pub name_en: String,
    pub rpc: Vec<String>,
    #[serde(default)]
    pub logs: Vec<String>,
    pub browser_rpc: Vec<String>,
    #[serde(default)]
    pub explorer: String,
    pub usdc: String,
    pub confirmations: u64,
    /// The block Eravon's contracts stand from; built in for chains 1, 10 and 8453.
    pub from: Option<u64>,
}
fn poll() -> u64 { 4000 }

/// The guild a shop takes unless its author picks another.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guild {
    pub address: String,
    pub name: String,
    pub name_en: String,
    pub site: String,
    pub premium_bps: u64,
    pub fee_bps: u64,
}

impl Config {
    pub fn load(path: &str) -> Result<Config> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
        let mut c: Config = toml::from_str(&text).with_context(|| format!("in {path}"))?;
        if c.secret_bytes().is_none() { bail!("secret: 64 hex digits"); }
        if !c.sample && (c.stand_in.is_some() || c.control.is_some() || c.ahead != 0) { bail!("stand_in, control and ahead are for a sample only"); }
        if c.chains.is_empty() { bail!("chains: at least one"); }
        if let Some(r) = &c.rehearsal {
            if c.sample { bail!("rehearsal: not beside sample"); }
            if r.token.len() < 32 { bail!("rehearsal.token: 32 characters or more"); }
            if c.chains.iter().any(|x| x.id != 11_155_111) { bail!("a rehearsal reads test networks only: chains is Sepolia (11155111)"); }
            if let Some(x) = c.shops.iter().find(|x| !akhuzan_market::consts::TEST_CHAIN_IDS.contains(&x.id)) { bail!("a rehearsal reads test networks only: {} is none", x.id); }
        } else if !c.sample {
            if c.chains.iter().any(|x| x.id != 1) { bail!("chains: Ethereum mainnet (1) only"); }
            if c.shops.iter().any(|x| ![1, 10, 8453].contains(&x.id)) { bail!("shops: Ethereum (1), OP Mainnet (10) and Base (8453) only"); }
        }
        for s in &mut c.shops { s.usdc = s.usdc.to_lowercase(); if s.logs.is_empty() { s.logs = s.rpc.clone() } }
        c.shops.sort_by_key(|x| x.id);
        for ch in &mut c.chains {
            for a in [&mut ch.usdc, &mut ch.registry, &mut ch.revocation, &mut ch.book] { *a = a.to_lowercase(); }
            ch.monthly = ch.monthly.take().map(|m| m.to_lowercase());
            if ch.logs.is_empty() { ch.logs = ch.rpc.clone(); }
        }
        c.chains.sort_by_key(|x| x.id);
        c.guild.address = c.guild.address.to_lowercase();
        for a in &mut c.admins { *a = a.to_lowercase(); }
        c.origin = c.origin.trim_end_matches('/').to_string();
        let plain = |u: &str| url::Url::parse(u).ok().map(|u| u.origin().ascii_serialization()).filter(|o| o != "null");
        for (k, z) in [("zikaron", &mut c.zikaron), ("eravon", &mut c.eravon)] {
            let Some(z) = z else { continue };
            z.origin = plain(&z.origin).with_context(|| format!("{k}.origin: scheme, host and port"))?;
            if z.origin == c.origin { bail!("{k}.origin: a host apart from the site's own"); }
            if !c.sample && !z.origin.starts_with("https:") { bail!("{k}.origin: https"); }
            for r in &mut z.reads { *r = plain(r).with_context(|| format!("{k}.reads: {r}"))?; }
            z.reads.sort(); z.reads.dedup();
        }
        if let (Some(a), Some(b)) = (&c.zikaron, &c.eravon) { if a.origin == b.origin { bail!("eravon.origin: a host apart from Zikaron's"); } }
        Ok(c)
    }
    pub fn secret_bytes(&self) -> Option<[u8; 32]> {
        akhuzan_market::crypto::hex_decode(&self.secret)?.try_into().ok()
    }
    pub fn host(&self) -> &str { self.origin.split("://").nth(1).unwrap_or(&self.origin) }
    pub fn chain(&self, id: u64) -> Option<&Chain> { self.chains.iter().find(|c| c.id == id) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn load(more: &str, chain: u64, shop: u64) -> Result<Config> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let at = std::env::temp_dir().join(format!("nedavah-config-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let a = format!("0x{}", "1".repeat(40));
        std::fs::write(&at, format!("listen = \"127.0.0.1:1\"\norigin = \"https://a.example\"\ndata = \"/d\"\nweb = \"/w\"\nsecret = \"{}\"\n[guild]\naddress = \"{a}\"\nname = \"g\"\nname_en = \"g\"\nsite = \"s\"\npremium_bps = 1\nfee_bps = 1\n[[chains]]\nid = {chain}\nname = \"n\"\nname_en = \"n\"\nrpc = []\nbrowser_rpc = []\nusdc = \"{a}\"\nconfirmations = 1\nregistry = \"{a}\"\nregistry_from = 1\nrevocation = \"{a}\"\nbook = \"{a}\"\nbook_from = 1\n[[shops]]\nid = {shop}\nname = \"n\"\nname_en = \"n\"\nrpc = []\nbrowser_rpc = []\nusdc = \"{a}\"\nconfirmations = 1\n{more}", "ab".repeat(32)))?;
        let c = Config::load(at.to_str().unwrap()); let _ = std::fs::remove_file(&at); c
    }
    #[test]
    fn a_rehearsal_reads_test_networks_only_and_the_site_none() {
        let r = format!("[rehearsal]\ntoken = \"{}\"\n", "t".repeat(32));
        assert!(load(&r, 11_155_111, 84_532).unwrap().rehearsal.is_some());
        for (c, s) in [(1, 84_532), (11_155_111, 1), (11_155_111, 8453), (84_532, 84_532)] { assert!(load(&r, c, s).is_err(), "{c} {s}"); }
        assert!(load("", 1, 8453).unwrap().rehearsal.is_none());
        assert!(load("", 11_155_111, 84_532).is_err() && load("[rehearsal]\ntoken = \"short\"\n", 11_155_111, 84_532).is_err());
    }
}
