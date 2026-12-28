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
    /// A file with the key that triggers monthly support, for its owner's eyes only. It needs a
    /// little ETH on each chain and can take nothing for itself.
    #[serde(default)]
    pub trigger_key: Option<PathBuf>,
    /// Sample only. Seconds this site's clock runs ahead of the world's.
    #[serde(default)]
    pub ahead: i64,
    #[serde(default)]
    pub admins: Vec<String>,
    pub chains: Vec<Chain>,
    pub guild: Guild,
    #[serde(default)]
    pub client_ip_header: Option<String>,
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
    /// The shops' chain facts, for the trading kernel. A chain without them has no shops.
    pub shop_from: Option<u64>,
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
        for ch in &mut c.chains {
            for a in [&mut ch.usdc, &mut ch.registry, &mut ch.revocation, &mut ch.book] { *a = a.to_lowercase(); }
            ch.monthly = ch.monthly.take().map(|m| m.to_lowercase());
            if ch.logs.is_empty() { ch.logs = ch.rpc.clone(); }
        }
        c.chains.sort_by_key(|x| x.id);
        c.guild.address = c.guild.address.to_lowercase();
        for a in &mut c.admins { *a = a.to_lowercase(); }
        c.origin = c.origin.trim_end_matches('/').to_string();
        Ok(c)
    }
    pub fn secret_bytes(&self) -> Option<[u8; 32]> {
        akhuzan_market::crypto::hex_decode(&self.secret)?.try_into().ok()
    }
    pub fn host(&self) -> &str { self.origin.split("://").nth(1).unwrap_or(&self.origin) }
    pub fn chain(&self, id: u64) -> Option<&Chain> { self.chains.iter().find(|c| c.id == id) }
}
