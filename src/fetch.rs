//! Fetching other people's pages.
//!
//! Two clients. The platform client speaks to a fixed list of hosts with request lines built
//! here. The open-web client takes any https address a reader pastes, so it resolves the name
//! once, refuses every address that is not on the public internet, connects to the address it
//! checked, and repeats all of that for every redirect.
use anyhow::{anyhow, bail, Result};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::Url;

const AGENT: &str = "link-preview/1.0";
const HOSTS: &[&str] = &[
    "www.youtube.com", "consent.youtube.com", "publish.x.com", "api.github.com", "github.com", "api.bilibili.com", "www.bilibili.com", "b23.tv",
    "soundcloud.com", "www.pixiv.net", "substack.com",
];

const FACES: &[&str] = &["yt3.googleusercontent.com", "yt3.ggpht.com", "avatars.githubusercontent.com", "i1.sndcdn.com", "substackcdn.com", "i.ytimg.com"];

pub struct Page {
    pub status: u16,
    pub url: Url,
    pub kind: String,
    pub body: String,
    /// The body was longer than the cap; what is here is its beginning.
    pub cut: bool,
}

pub struct Fetcher {
    platform: reqwest::Client,
    stand_in: Option<(reqwest::Client, String)>,
    /// A rehearsal's made-up accounts, asked before the real platform.
    stage: Option<Arc<crate::rehearsal::Stage>>,
    own_host: String,
    /// When each host may be asked next, so nobody is hammered.
    next: Mutex<HashMap<String, Instant>>,
    slots: tokio::sync::Semaphore,
}

impl Fetcher {
    pub fn new(stand_in: Option<String>, stage: Option<Arc<crate::rehearsal::Stage>>, own_host: &str) -> Result<Fetcher> {
        let platform = reqwest::Client::builder()
            .user_agent(AGENT)
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::custom(|a| {
                let ok = a.previous().len() < 6 && a.url().scheme() == "https" && a.url().host_str().is_some_and(|h| HOSTS.contains(&h));
                if ok { a.follow() } else { a.stop() }
            }))
            .build()?;
        let stand_in = match stand_in {
            Some(u) => Some((reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).redirect(reqwest::redirect::Policy::none()).build()?, u.trim_end_matches('/').to_string())),
            None => None,
        };
        Ok(Fetcher { platform, stand_in, stage, own_host: own_host.split(':').next().unwrap_or("").to_string(), next: Mutex::default(), slots: tokio::sync::Semaphore::new(8) })
    }

    /// The sample's stand-in platforms: the same request, asked of a server of our own that
    /// answers in the platform's own shape. `None` when it knows nothing of the address.
    async fn from_stand_in(&self, url: &Url, cap: usize) -> Result<Option<Page>> {
        if let Some((status, kind, mut body)) = self.stage.as_ref().and_then(|s| s.page(url)) { let cut = body.len() > cap; if cut { let mut n = cap; while !body.is_char_boundary(n) { n -= 1 } body.truncate(n) } return Ok(Some(Page { status, url: url.clone(), kind: kind.into(), body, cut })) }
        let Some((client, base)) = &self.stand_in else { return Ok(None) };
        let at = format!("{base}/{}{}{}", url.host_str().unwrap_or(""), url.path(), url.query().map(|q| format!("?{q}")).unwrap_or_default());
        let res = client.get(at).send().await?;
        if res.headers().contains_key("x-not-mine") { return Ok(None) }
        read(res, url.clone(), cap).await.map(Some)
    }

    async fn turn(&self, host: &str, gap: Duration) {
        let wait = {
            let mut m = self.next.lock().unwrap_or_else(|e| e.into_inner());
            let at = m.get(host).copied().unwrap_or_else(Instant::now).max(Instant::now());
            m.insert(host.to_string(), at + gap);
            at.saturating_duration_since(Instant::now())
        };
        if !wait.is_zero() { tokio::time::sleep(wait).await }
    }

    pub async fn platform(&self, url: &str, cap: usize) -> Result<Page> {
        let url = Url::parse(url)?;
        let host = url.host_str().unwrap_or("").to_string();
        if url.scheme() != "https" || !HOSTS.contains(&host.as_str()) { bail!("{host}: not a platform") }
        if let Some(p) = self.from_stand_in(&url, cap).await? { return Ok(p) }
        let _slot = self.slots.acquire().await?;
        self.turn(&host, Duration::from_millis(600)).await;
        let mut req = self.platform.get(url.clone()).header("Accept-Language", "en");
        if host == "api.github.com" { req = req.header("Accept", "application/vnd.github+json") }
        let res = req.send().await.map_err(|e| anyhow!("{host}: {}", e.without_url()))?;
        let last = res.url().clone();
        read(res, last, cap).await
    }

    /// A face from the places platforms keep them.
    pub async fn picture(&self, url: &Url, cap: usize) -> Result<Vec<u8>> {
        let h = url.host_str().unwrap_or("");
        if url.scheme() != "https" || !(FACES.contains(&h) || h.ends_with(".hdslb.com")) { bail!("{h}: no faces from there") }
        let _slot = self.slots.acquire().await?;
        let res = self.platform.get(url.clone()).send().await.map_err(|e| anyhow!("{h}: {}", e.without_url()))?;
        if !res.status().is_success() { bail!("{h}: HTTP {}", res.status()) }
        let (mut out, mut s) = (Vec::new(), res.bytes_stream());
        while let Some(c) = s.next().await { let c = c.map_err(|e| anyhow!("{}", e.without_url()))?; if out.len() + c.len() > cap { bail!("too large") } out.extend_from_slice(&c) }
        Ok(out)
    }

    pub async fn open(&self, url: &Url, cap: usize) -> Result<Page> {
        if let Some(p) = self.from_stand_in(url, cap).await? { return Ok(p) }
        let _slot = self.slots.acquire().await?;
        let started = Instant::now();
        let mut at = url.clone();
        for _ in 0..6 {
            let host = allowed(&at, &self.own_host)?;
            self.turn(&host, Duration::from_millis(400)).await;
            let addrs: Vec<SocketAddr> = tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host.as_str(), 443))).await.map_err(|_| anyhow!("name lookup timed out"))??.collect();
            if addrs.is_empty() || !addrs.iter().all(|a| public(a.ip())) { bail!("not a public address") }
            let left = Duration::from_secs(20).saturating_sub(started.elapsed());
            if left.is_zero() { bail!("timed out") }
            let client = reqwest::Client::builder()
                .user_agent(AGENT).no_proxy().redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(5)).timeout(left.min(Duration::from_secs(12)))
                .resolve_to_addrs(&host, &addrs).build()?;
            let res = client.get(at.clone()).header("Accept", "text/html,application/xhtml+xml,application/json,text/plain").send().await.map_err(|e| anyhow!("{}", e.without_url()))?;
            if res.status().is_redirection() {
                let to = res.headers().get("location").and_then(|v| v.to_str().ok()).ok_or_else(|| anyhow!("a redirect to nowhere"))?;
                at = at.join(to)?;
                if at.scheme() == "http" { let _ = at.set_scheme("https"); }
                continue;
            }
            return read(res, at, cap).await;
        }
        bail!("too many redirects")
    }
}

async fn read(res: reqwest::Response, url: Url, cap: usize) -> Result<Page> {
    let status = res.status().as_u16();
    let kind = res.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
    let texty = ["text/html", "application/xhtml", "text/plain", "json", "xml"].iter().any(|k| kind.contains(k));
    let mut body = Vec::new();
    let mut cut = false;
    if texty {
        let mut s = res.bytes_stream();
        while let Some(chunk) = s.next().await {
            let chunk = chunk.map_err(|e| anyhow!("{}", e.without_url()))?;
            let room = cap - body.len();
            if chunk.len() > room { body.extend_from_slice(&chunk[..room]); cut = true; break }
            body.extend_from_slice(&chunk);
        }
    }
    Ok(Page { status, url, kind, body: String::from_utf8_lossy(&body).into_owned(), cut })
}

/// The host to connect to, or why the address may not be fetched.
fn allowed(url: &Url, own: &str) -> Result<String> {
    if url.scheme() != "https" { bail!("only https") }
    if url.port().is_some_and(|p| p != 443) { bail!("only the usual port") }
    if !url.username().is_empty() || url.password().is_some() { bail!("no user in the address") }
    let host = match url.host() {
        Some(url::Host::Domain(d)) => d.trim_end_matches('.').to_lowercase(),
        _ => bail!("a name, not a number"),
    };
    let bad = [".local", ".internal", ".localhost", ".lan", ".home.arpa", ".onion", ".test", ".invalid"];
    if !host.contains('.') || bad.iter().any(|b| host.ends_with(b)) || host == own { bail!("not a public name") }
    Ok(host)
}

pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => public4(a),
        IpAddr::V6(a) => public6(a),
    }
}
fn public4(a: Ipv4Addr) -> bool {
    let o = a.octets();
    !(o[0] == 0 || o[0] == 10 || o[0] == 127 || o[0] >= 224
        || (o[0] == 100 && (64..128).contains(&o[1]))
        || (o[0] == 169 && o[1] == 254)
        || (o[0] == 172 && (16..32).contains(&o[1]))
        || (o[0] == 192 && o[1] == 168)
        || (o[0] == 192 && o[1] == 0 && (o[2] == 0 || o[2] == 2))
        || (o[0] == 192 && o[1] == 88 && o[2] == 99)
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
        || (o[0] == 198 && o[1] == 51 && o[2] == 100)
        || (o[0] == 203 && o[1] == 0 && o[2] == 113))
}
fn public6(a: Ipv6Addr) -> bool {
    let s = a.segments();
    if let Some(v4) = a.to_ipv4_mapped() { return public4(v4) }
    if s[0] == 0x64 && s[1] == 0xff9b { return public4(Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8)) }
    (s[0] & 0xe000) == 0x2000
        && !(s[0] == 0x2001 && s[1] < 0x200)
        && !(s[0] == 0x2001 && s[1] == 0xdb8)
        && s[0] != 0x2002
        && !(s[0] == 0x3fff && s[1] < 0x1000)
}

pub type Net = Arc<Fetcher>;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_public_internet() {
        for bad in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "224.0.0.1", "255.255.255.255", "198.18.0.1", "::1", "::", "fe80::1", "fc00::1", "::ffff:127.0.0.1", "::ffff:10.0.0.1", "64:ff9b::7f00:1", "2002:7f00:1::", "2001:db8::1", "2001::1"] {
            assert!(!public(bad.parse().unwrap()), "{bad}");
        }
        for good in ["1.1.1.1", "93.184.216.34", "172.32.0.1", "2606:4700::1111", "::ffff:1.1.1.1"] { assert!(public(good.parse().unwrap()), "{good}"); }
    }
    #[test]
    fn addresses_a_page_may_have() {
        let ok = |u: &str| allowed(&Url::parse(u).unwrap(), "nedavah.xyz").is_ok();
        assert!(ok("https://example.org/a?b#c"));
        for bad in ["http://example.org/", "https://127.0.0.1/", "https://2130706433/", "https://0x7f.1/", "https://[::1]/", "https://localhost/", "https://a.local/", "https://u:p@example.org/", "https://example.org:8443/", "https://nedavah.xyz/x", "https://router/"] { assert!(!ok(bad), "{bad}"); }
    }
}
