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
    /// Zikaron's web client, on a host of its own.
    pub zikaron: Option<Client>,
}

/// Zikaron's web client: files and nothing else. It keeps an identity's keys in the reader's
/// browser, so it stands on a host apart, out of reach of the site's own pages. Until its files are
/// there the host sends people on to the site, and the site does not speak of it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Client {
    pub origin: String,
    pub files: PathBuf,
    /// Where it may read from: nodes of the chain and the log index.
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
        if !c.sample && c.chains.iter().any(|x| x.id != 1) { bail!("chains: Ethereum mainnet (1) only"); }
        if !c.sample && c.shops.iter().any(|x| ![1, 10, 8453].contains(&x.id)) { bail!("shops: Ethereum (1), OP Mainnet (10) and Base (8453) only"); }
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
        if let Some(z) = &mut c.zikaron {
            let plain = |u: &str| url::Url::parse(u).ok().map(|u| u.origin().ascii_serialization()).filter(|o| o != "null");
            z.origin = plain(&z.origin).context("zikaron.origin: scheme, host and port")?;
            if z.origin == c.origin { bail!("zikaron.origin: a host apart from the site's own"); }
            if !c.sample && !z.origin.starts_with("https:") { bail!("zikaron.origin: https"); }
            for r in &mut z.reads { *r = plain(r).with_context(|| format!("zikaron.reads: {r}"))?; }
            z.reads.sort(); z.reads.dedup();
        }
        Ok(c)
    }
    pub fn secret_bytes(&self) -> Option<[u8; 32]> {
        akhuzan_market::crypto::hex_decode(&self.secret)?.try_into().ok()
    }
    pub fn host(&self) -> &str { self.origin.split("://").nth(1).unwrap_or(&self.origin) }
    pub fn chain(&self, id: u64) -> Option<&Chain> { self.chains.iter().find(|c| c.id == id) }
}
