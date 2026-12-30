//! From a pasted link to a work: which platform, which account published it, what and when.
//! And from an account to its public profile text, where the `zikaron:0x…` marker lives.
//!
//! The account always comes from the platform's own answer. An address can say anything.
use crate::fetch::{Net, Page};
use serde::Serialize;
use serde_json::Value;
use url::Url;

/// A page that could not be read now, or an address that names nothing we can open.
#[derive(Debug)]
pub enum Miss {
    /// Not an address of a page.
    NotALink,
    /// The platform says there is no such thing.
    Gone,
    /// Timed out, refused us, or answered something we do not recognise.
    Unread(String),
}
type R<T> = Result<T, Miss>;
fn unread(m: impl Into<String>) -> Miss { Miss::Unread(m.into()) }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    YoutubeVideo(String),
    YoutubeChannel(String),
    XPost(String),
    XProfile(String),
    GithubRepo(String, String),
    GithubGist(String),
    GithubUser(String),
    BiliVideo(String),
    BiliUser(String),
    BiliShort(String),
    PixivWork(String),
    PixivUser(String),
    SoundTrack(String),
    SoundUser(String),
    SubstackUser(String),
    Web(Url),
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Work {
    pub url: String,
    pub platform: &'static str,
    pub kind: &'static str,
    pub handle: Option<String>,
    pub stable_id: Option<String>,
    pub author_name: Option<String>,
    pub title: String,
    pub published_at: Option<i64>,
    pub precision: &'static str,
    pub thumb: Option<String>,
    pub repost: Option<bool>,
    /// `platform`: the platform says so. `self`: the page says so of itself. `reader`: typed in.
    pub source: &'static str,
}

/// What an account says of itself in public.
#[derive(Debug, Clone)]
pub struct Profile {
    pub platform: &'static str,
    /// The spelling to write into Zikaron and to compare by.
    pub handle: String,
    pub also: Vec<String>,
    pub stable_id: Option<String>,
    pub display: String,
    pub avatar: Option<String>,
    pub text: String,
    /// Where a reader sees the text.
    pub page: String,
    pub cut: bool,
}

pub enum Found { Work(Box<Work>), Profile(Profile) }

fn seg(u: &Url) -> Vec<String> { u.path_segments().map(|s| s.filter(|x| !x.is_empty()).map(str::to_string).collect()).unwrap_or_default() }
fn digits(s: &str) -> bool { !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()) }
fn word(s: &str, max: usize, more: &str) -> bool { !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c)) }

/// Finds the first address in whatever was pasted, share text included.
pub fn find_link(text: &str) -> Option<Url> {
    let t = text.trim();
    let at = t.find("https://").or_else(|| t.find("http://"));
    let raw = match at {
        Some(i) => t[i..].split(|c: char| c.is_whitespace() || "，。；！？、）】》」』”<>\"".contains(c)).next().unwrap_or(""),
        None if !t.contains(char::is_whitespace) && t.contains('.') && t.len() < 2048 => t,
        None => return None,
    };
    let raw = if raw.starts_with("http") { raw.to_string() } else { format!("https://{raw}") };
    let mut u = Url::parse(raw.trim_end_matches([')', ']', ','])).ok()?;
    if u.scheme() == "http" { u.set_scheme("https").ok()?; }
    let host = u.host_str()?;
    if u.scheme() != "https" || !host.contains('.') || u.as_str().len() > 2048 { return None }
    Some(u)
}

/// The places that say who published what is on them.
pub fn on_platform(u: &Url) -> bool { let h = u.host_str().unwrap_or("").trim_start_matches("www.").to_lowercase(); ["youtube.com", "youtu.be", "x.com", "twitter.com", "github.com", "bilibili.com", "b23.tv", "pixiv.net", "soundcloud.com"].iter().any(|p| h == *p || h.ends_with(&format!(".{p}"))) }
pub fn target(u: &Url) -> Option<Target> {
    let host = u.host_str()?.trim_start_matches("www.").to_lowercase();
    let s = seg(u);
    let at = |i: usize| s.get(i).map(String::as_str).unwrap_or("");
    let q = |k: &str| u.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.into_owned());
    let video = |id: &str| (id.len() == 11 && word(id, 11, "-_")).then(|| Target::YoutubeVideo(id.to_string()));
    match host.as_str() {
        "youtu.be" => video(at(0)),
        "youtube.com" | "m.youtube.com" | "music.youtube.com" => match at(0) {
            "watch" => video(&q("v")?),
            "shorts" | "live" | "embed" => video(at(1)),
            "channel" => word(at(1), 24, "-_").then(|| Target::YoutubeChannel(format!("channel/{}", at(1)))),
            h if h.starts_with('@') && h.len() < 400 => Some(Target::YoutubeChannel(h.to_string())),
            _ => Some(Target::Web(u.clone())),
        },
        "x.com" | "twitter.com" | "mobile.twitter.com" | "mobile.x.com" => {
            let id = s.iter().position(|x| x == "status" || x == "statuses").and_then(|i| s.get(i + 1)).filter(|d| digits(d));
            match id {
                Some(d) => Some(Target::XPost(d.clone())),
                None if word(at(0), 15, "_") && s.len() == 1 => Some(Target::XProfile(at(0).to_string())),
                None => Some(Target::Web(u.clone())),
            }
        }
        "github.com" => match s.len() {
            1 if word(at(0), 39, "-") => Some(Target::GithubUser(at(0).into())),
            n if n >= 2 && word(at(0), 39, "-") && word(at(1), 100, "-_.") && !["settings", "features", "topics", "orgs", "marketplace", "sponsors", "search"].contains(&at(0)) => Some(Target::GithubRepo(at(0).into(), at(1).trim_end_matches(".git").into())),
            _ => Some(Target::Web(u.clone())),
        },
        "gist.github.com" => s.last().filter(|x| word(x, 64, "")).map(|x| Target::GithubGist(x.clone())),
        "bilibili.com" | "m.bilibili.com" => {
            let id = if at(0) == "video" { at(1) } else { "" };
            if (id.starts_with("BV") && word(id, 16, "")) || (id.to_lowercase().starts_with("av") && digits(&id[2..])) { Some(Target::BiliVideo(id.into())) } else { Some(Target::Web(u.clone())) }
        }
        "space.bilibili.com" => digits(at(0)).then(|| Target::BiliUser(at(0).into())),
        "b23.tv" => word(at(0), 32, "").then(|| Target::BiliShort(at(0).into())),
        "pixiv.net" => {
            let s: Vec<&String> = s.iter().filter(|x| x.as_str() != "en").collect();
            match (s.first().map(|x| x.as_str()), s.get(1)) {
                (Some("artworks"), Some(id)) if digits(id) => Some(Target::PixivWork(id.to_string())),
                (Some("users"), Some(id)) if digits(id) => Some(Target::PixivUser(id.to_string())),
                _ => Some(Target::Web(u.clone())),
            }
        }
        "soundcloud.com" | "m.soundcloud.com" => match s.len() {
            1 if word(at(0), 64, "-_") => Some(Target::SoundUser(at(0).to_lowercase())),
            2 if word(at(0), 64, "-_") && word(at(1), 200, "-_") => Some(Target::SoundTrack(format!("{}/{}", at(0), at(1)))),
            _ => Some(Target::Web(u.clone())),
        },
        "substack.com" if at(0).starts_with('@') && s.len() == 1 => Some(Target::SubstackUser(at(0)[1..].to_lowercase())),
        _ => Some(Target::Web(u.clone())),
    }
}

/// The one spelling two names of the same account share. `None`: not a name on that platform.
pub fn canonical(platform: &str, handle: &str) -> Option<String> {
    let mut h = handle.trim();
    if let Some(i) = h.find("://") {
        let u = Url::parse(h).ok()?;
        let _ = i;
        return match target(&u)? {
            Target::XProfile(x) if platform == "x" => canonical("x", &x),
            Target::GithubUser(x) if platform == "github" => canonical("github", &x),
            Target::YoutubeChannel(x) if platform == "youtube" => canonical("youtube", x.trim_start_matches("channel/")),
            Target::BiliUser(x) if platform == "bilibili" => Some(x),
            Target::PixivUser(x) if platform == "pixiv" => Some(x),
            Target::SoundUser(x) if platform == "soundcloud" => Some(x),
            Target::SubstackUser(x) if platform == "substack" => Some(x),
            _ if platform == "web" => u.host_str().map(|h| h.to_lowercase()),
            _ => None,
        };
    }
    h = h.strip_prefix('@').unwrap_or(h);
    match platform {
        "x" => word(h, 15, "_").then(|| h.to_lowercase()),
        "github" => word(h, 39, "-").then(|| h.to_lowercase()),
        "youtube" if h.starts_with("UC") && h.len() == 24 && word(h, 24, "-_") => Some(h.to_string()),
        "youtube" => {
            let d = percent(h).to_lowercase();
            (!d.is_empty() && !d.contains(char::is_whitespace)).then_some(d)
        }
        "bilibili" | "pixiv" => digits(h).then(|| h.to_string()),
        "substack" | "soundcloud" => word(h, 64, "-_").then(|| h.to_lowercase()),
        "web" => { let h = h.trim_end_matches('.').to_lowercase(); (h.contains('.') && word(&h, 253, "-.")).then_some(h) }
        _ => None,
    }
}
fn percent(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(v); i += 3; continue }
        }
        o.push(b[i]); i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}

/// Every identity a text points at, lowercase, in order.
pub fn markers(text: &str) -> Vec<String> {
    let low = text.to_lowercase();
    let b = low.as_bytes();
    let mut out: Vec<String> = Vec::new();
    let mut from = 0;
    while let Some(i) = low[from..].find("zikaron:0x").map(|i| i + from) {
        from = i + 10;
        if i > 0 && b[i - 1].is_ascii_alphanumeric() { continue }
        let hex: String = low[from..].chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        if hex.len() == 40 { let r = format!("0x{hex}"); if !out.contains(&r) { out.push(r) } }
    }
    out
}
/// A post counts only when the marker has a line to itself: a warning about somebody's
/// marker quotes it inside a sentence.
fn own_line(text: &str) -> String {
    text.lines().map(str::trim).filter(|l| l.to_lowercase().starts_with("zikaron:0x") && l.len() == 50).collect::<Vec<_>>().join("\n")
}

/// What a post says to show whose the account is. X takes a bare address for a coin and rewrites
/// every link, so the identity stands in it as sixteen letters and digits worked out from it.
const SAYS: [&str; 2] = ["我的 nedavah 创作者身份", "My creator identity on nedavah"];
pub fn code(root: &str) -> String {
    let h = akhuzan_market::crypto::sha256(format!("nedavah.post/1\n{root}").as_bytes());
    let n = h[..10].iter().fold(0u128, |n, b| n << 8 | u128::from(*b));
    (0..16).rev().map(|i| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ"[(n >> (5 * i) & 31) as usize] as char).collect()
}
/// The line to post, in Chinese and in English.
pub fn says(root: &str) -> [String; 2] {
    let c = code(root).as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-");
    [format!("{}：{c}", SAYS[0]), format!("{}: {c}", SAYS[1])]
}
/// The codes in a post, wherever they stand: X runs a link up against the word before it, so what
/// follows a code is no part of it.
fn codes(text: &str) -> Vec<String> {
    let b = text.to_uppercase().into_bytes();
    let fits = |w: &[u8]| w.iter().enumerate().all(|(i, c)| if i % 5 == 4 { *c == b'-' } else { c.is_ascii_alphanumeric() });
    (0..b.len().saturating_sub(18)).filter(|i| (*i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'-')) && fits(&b[*i..i + 19]))
        .map(|i| format!("nedavah:{}", String::from_utf8_lossy(&b[i..i + 19]).replace('-', ""))).collect()
}
/// Whether a page's text points at this identity, by its address or by its code.
pub fn points_at(text: &str, root: &str) -> bool { markers(text).iter().any(|r| r == root) || text.lines().any(|l| l == format!("nedavah:{}", code(root))) }
/// Whether it points at any.
pub fn points(text: &str) -> bool { !markers(text).is_empty() || text.lines().any(|l| l.strip_prefix("nedavah:").is_some_and(|c| c.len() == 16)) }

/// The JSON value that starts right after `lead` in a page.
fn json_after(body: &str, lead: &str) -> Option<Value> {
    let rest = &body[body.find(lead)? + lead.len()..];
    serde_json::Deserializer::from_str(rest).into_iter::<Value>().next()?.ok()
}
fn s(v: &Value, path: &str) -> Option<String> {
    let x = v.pointer(path)?;
    let t = x.as_str().map(str::to_string).or_else(|| x.as_i64().map(|n| n.to_string()))?;
    (!t.is_empty()).then_some(t)
}
pub fn clean(t: &str, max: usize) -> String {
    let t: String = t.chars().filter(|c| !c.is_control() || c.is_whitespace()).filter(|c| !matches!(*c as u32, 0x200e | 0x200f | 0x202a..=0x202e | 0x2066..=0x2069 | 0xfeff)).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= max { return t }
    t.chars().take(max - 1).collect::<String>() + "…"
}
fn https(u: Option<String>) -> Option<String> { u.map(|x| x.replacen("http://", "https://", 1)).filter(|x| (x.starts_with("https://") || x.starts_with("/art/")) && x.len() < 1000) }

fn entities(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find('&') {
        o.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(j) = rest.find(';').filter(|j| *j < 12) else { o.push('&'); rest = &rest[1..]; continue };
        let name = &rest[1..j];
        let c = match name {
            "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''), "nbsp" => Some(' '), "mdash" => Some('—'), "hellip" => Some('…'),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match c { Some(c) => { o.push(c); rest = &rest[j + 1..] } None => { o.push('&'); rest = &rest[1..] } }
    }
    o + rest
}
fn strip_tags(h: &str) -> String {
    let h = h.replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n");
    let mut o = String::new();
    let mut inside = false;
    for c in h.chars() { match c { '<' => inside = true, '>' if inside => inside = false, _ if !inside => o.push(c), _ => {} } }
    entities(&o)
}

/// `<meta>` and `<link>` tags of a page's head, and its JSON-LD blocks.
pub struct Head { metas: Vec<(String, String)>, canonical: Option<String>, title: Option<String>, ld: Vec<Value>, time: Option<String> }
pub fn head(body: &str) -> Head {
    let mut h = Head { metas: vec![], canonical: None, title: None, ld: vec![], time: None };
    let low = body.to_ascii_lowercase();
    let mut i = 0;
    while let Some(k) = low[i..].find('<').map(|k| k + i) {
        let Some(e) = low[k..].find('>').map(|e| e + k) else { break };
        let tag = &low[k + 1..e];
        i = e + 1;
        if tag.starts_with("meta") {
            let a = attrs(&body[k + 5..e]);
            let get = |n: &str| a.iter().find(|(x, _)| x == n).map(|(_, v)| v.clone());
            if let (Some(n), Some(c)) = (get("property").or_else(|| get("name")).or_else(|| get("itemprop")), get("content")) { h.metas.push((n.to_lowercase(), c)) }
        } else if tag.starts_with("link") {
            let a = attrs(&body[k + 5..e]);
            if a.iter().any(|(n, v)| n == "rel" && v.eq_ignore_ascii_case("canonical")) { h.canonical = a.into_iter().find(|(n, _)| n == "href").map(|(_, v)| v) }
        } else if tag == "title" || tag.starts_with("title ") {
            if let Some(j) = low[i..].find("</title") { if h.title.is_none() { h.title = Some(entities(&body[i..i + j])) } i += j }
        } else if tag.starts_with("time") && h.time.is_none() {
            h.time = attrs(&body[k + 5..e]).into_iter().find(|(n, _)| n == "datetime").map(|(_, v)| v);
        } else if tag.starts_with("script") {
            let Some(j) = low[i..].find("</script") else { break };
            if tag.contains("ld+json") { if let Ok(v) = serde_json::from_str::<Value>(body[i..i + j].trim()) { match v { Value::Array(a) => h.ld.extend(a), v => { if let Some(Value::Array(g)) = v.get("@graph") { h.ld.extend(g.clone()) } h.ld.push(v) } } } }
            i += j;
        } else if tag.starts_with("style") { if let Some(j) = low[i..].find("</style") { i += j } }
    }
    h
}
impl Head {
    pub fn meta(&self, n: &str) -> Option<String> { self.metas.iter().find(|(k, v)| k == n && !v.trim().is_empty()).map(|(_, v)| v.clone()) }
    fn ld(&self, k: &str) -> Option<Value> { self.ld.iter().filter(|v| v.get("@type").is_some()).find_map(|v| v.get(k).filter(|x| !x.is_null()).cloned()) }
}
fn attrs(t: &str) -> Vec<(String, String)> {
    let c: Vec<char> = t.chars().collect();
    let (mut i, mut out) = (0, vec![]);
    while i < c.len() {
        while i < c.len() && (c[i].is_whitespace() || c[i] == '/') { i += 1 }
        let a = i;
        while i < c.len() && !c[i].is_whitespace() && c[i] != '=' && c[i] != '/' { i += 1 }
        let name: String = c[a..i].iter().collect::<String>().to_lowercase();
        while i < c.len() && c[i].is_whitespace() { i += 1 }
        let mut val = String::new();
        if i < c.len() && c[i] == '=' {
            i += 1;
            while i < c.len() && c[i].is_whitespace() { i += 1 }
            if i < c.len() && (c[i] == '"' || c[i] == '\'') { let q = c[i]; i += 1; let a = i; while i < c.len() && c[i] != q { i += 1 } val = c[a..i.min(c.len())].iter().collect(); i += 1 }
            else { let a = i; while i < c.len() && !c[i].is_whitespace() { i += 1 } val = c[a..i].iter().collect() }
        }
        if name.is_empty() { i += 1; continue }
        out.push((name, entities(&val)));
    }
    out
}

/// Seconds since 1970 of an ISO time, or of a bare date (then with `day` precision).
pub fn when(t: &str) -> Option<(i64, &'static str)> {
    let t = t.trim();
    let n = |a: usize, b: usize| t.get(a..b).and_then(|x| x.parse::<i64>().ok());
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    if t.as_bytes().get(4) != Some(&b'-') || !(1..=12).contains(&m) || !(1..=31).contains(&d) || !(1970..3000).contains(&y) { return None }
    let (yy, mm) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mm + 2) / 5 + d - 1 - 719468;
    let day = days * 86400;
    if t.len() < 16 { return Some((day, "day")) }
    let (h, mi, se) = (n(11, 13)?, n(14, 16)?, if t.as_bytes().get(16) == Some(&b':') { n(17, 19)? } else { 0 });
    let tail = t.get(16..).unwrap_or("");
    let off = tail.rfind(['+', '-']).and_then(|i| { let z = &tail[i..]; let sign = if z.starts_with('-') { -1 } else { 1 }; let dz: String = z[1..].chars().filter(char::is_ascii_digit).collect(); (dz.len() >= 4).then(|| sign * (dz[..2].parse::<i64>().unwrap_or(0) * 3600 + dz[2..4].parse::<i64>().unwrap_or(0) * 60)) }).unwrap_or(0);
    Some((day + h * 3600 + mi * 60 + se - off, "second"))
}
fn english_day(t: &str) -> Option<i64> {
    let mut p = t.replace(',', " ");
    p = p.split_whitespace().collect::<Vec<_>>().join(" ");
    let w: Vec<&str> = p.split(' ').collect();
    let m = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"].iter().position(|x| Some(x) == w.first())? + 1;
    when(&format!("{:04}-{m:02}-{:02}", w.get(2)?.parse::<i64>().ok()?, w.get(1)?.parse::<i64>().ok()?)).map(|x| x.0)
}

fn answered(p: &Page) -> R<Value> {
    if p.status == 404 { return Err(Miss::Gone) }
    if p.status != 200 || !p.kind.contains("json") { return Err(unread(format!("HTTP {}", p.status))) }
    serde_json::from_str(&p.body).map_err(|_| unread("not JSON"))
}

pub struct Resolver { pub net: Net }

impl Resolver {
    async fn get(&self, url: &str, cap: usize) -> R<Page> { self.net.platform(url, cap).await.map_err(|e| unread(e.to_string())) }

    /// Where an address ends up, after what it is sent on to.
    pub async fn lands(&self, u: &Url) -> Option<Url> { self.net.open(u, 1 << 14).await.ok().map(|p| p.url) }
    pub async fn find(&self, u: &Url) -> R<Found> {
        let t = target(u).ok_or(Miss::NotALink)?;
        self.of(t).await
    }
    async fn of(&self, t: Target) -> R<Found> {
        let work = |w: Work| Ok(Found::Work(Box::new(w)));
        match t {
            Target::YoutubeVideo(id) => work(self.youtube(&id).await?),
            Target::XPost(id) => work(self.x_post(&id).await?.0),
            Target::GithubRepo(o, r) => work(self.repo(&o, &r).await?),
            Target::GithubGist(id) => work(self.gist(&id).await?),
            Target::BiliVideo(id) => work(self.bili(&id).await?),
            Target::BiliShort(id) => {
                let p = self.get(&format!("https://b23.tv/{id}"), 4096).await?;
                let to = target(&p.url).filter(|t| matches!(t, Target::BiliVideo(_) | Target::BiliUser(_))).ok_or(Miss::Gone)?;
                Box::pin(self.of(to)).await
            }
            Target::PixivWork(id) => work(self.pixiv(&id).await?),
            Target::SoundTrack(p) => work(self.track(&p).await?),
            Target::Web(u) => work(self.page(&u).await?),
            t => Ok(Found::Profile(self.profile_of(&t).await?)),
        }
    }

    async fn youtube(&self, id: &str) -> R<Work> {
        let url = format!("https://www.youtube.com/watch?v={id}");
        let mut w = Work { url: url.clone(), platform: "youtube", kind: "video", precision: "none", source: "platform", thumb: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")), ..Default::default() };
        let page = self.get(&format!("{url}&hl=en"), 5 << 20).await;
        if let Ok(p) = &page {
            if let Some(v) = json_after(&p.body, "ytInitialPlayerResponse = ") {
                let m = v.pointer("/microformat/playerMicroformatRenderer").cloned().unwrap_or_default();
                w.title = s(&v, "/videoDetails/title").or_else(|| s(&m, "/title/simpleText")).unwrap_or_default();
                w.stable_id = s(&m, "/externalChannelId").or_else(|| s(&v, "/videoDetails/channelId"));
                if let Some(t) = s(&v, "/videoDetails/thumbnail/thumbnails/0/url").filter(|t| t.starts_with("/art/")) { w.thumb = Some(t) }
                w.author_name = s(&m, "/ownerChannelName").or_else(|| s(&v, "/videoDetails/author"));
                if m.get("isShortsEligible").and_then(Value::as_bool) == Some(true) { w.kind = "short" }
                if let Some((t, p)) = s(&m, "/publishDate").as_deref().and_then(when) { w.published_at = Some(t); w.precision = p }
            }
        }
        if w.stable_id.is_none() || w.title.is_empty() {
            // The page did not say; the embed answer names the channel by its handle.
            let v = answered(&self.get(&format!("https://www.youtube.com/oembed?format=json&url={}", enc(&url)), 1 << 16).await?)?;
            w.title = s(&v, "/title").unwrap_or(w.title);
            w.author_name = s(&v, "/author_name").or(w.author_name);
            let at = s(&v, "/author_url").ok_or_else(|| unread("no author in the answer"))?;
            let at = Url::parse("https://www.youtube.com/").ok().and_then(|b| b.join(&at).ok()).ok_or_else(|| unread("author"))?;
            let Some(Target::YoutubeChannel(c)) = target(&at) else { return Err(unread("author")) };
            w.stable_id = Some(self.channel(&c).await?.0);
        }
        w.handle = w.stable_id.clone();
        w.title = clean(&w.title, 300);
        Ok(w)
    }
    /// (channel id, handle, title, description, avatar)
    async fn channel(&self, c: &str) -> R<(String, Option<String>, String, String, Option<String>)> {
        let p = self.get(&format!("https://www.youtube.com/{c}?hl=en"), 5 << 20).await?;
        if p.status == 404 { return Err(Miss::Gone) }
        let v = json_after(&p.body, "ytInitialData = ").ok_or_else(|| unread("channel page not recognised"))?;
        let m = v.pointer("/metadata/channelMetadataRenderer").ok_or_else(|| unread("channel page not recognised"))?;
        let id = s(m, "/externalId").ok_or_else(|| unread("channel page not recognised"))?;
        let handle = s(m, "/vanityChannelUrl").and_then(|u| u.rsplit("/@").next().map(percent)).filter(|h| !h.contains('/'));
        Ok((id, handle, s(m, "/title").unwrap_or_default(), s(m, "/description").unwrap_or_default(), https(s(m, "/avatar/thumbnails/0/url"))))
    }

    /// The post and the text in it. The text is the post's own, never the display name beside it.
    async fn x_post(&self, id: &str) -> R<(Work, String)> {
        let v = answered(&self.get(&format!("https://publish.x.com/oembed?omit_script=1&dnt=true&url={}", enc(&format!("https://x.com/i/status/{id}"))), 1 << 18).await?)?;
        let who = s(&v, "/author_url").and_then(|u| u.rsplit('/').next().map(str::to_string)).ok_or_else(|| unread("no author in the answer"))?;
        let html = s(&v, "/html").unwrap_or_default();
        let text = html.find("<p").and_then(|i| html[i..].find('>').map(|j| i + j + 1)).and_then(|a| html[a..].find("</p>").map(|b| strip_tags(&html[a..a + b]))).unwrap_or_default();
        let n: u64 = id.parse().map_err(|_| Miss::NotALink)?;
        // Ids carry their own clock since November 2010; before that only the printed day is known.
        let (at, precision) = if n > 30_000_000_000 { (Some((((n >> 22) + 1_288_834_974_657) / 1000) as i64), "second") } else {
            (html.rfind("\">").and_then(|i| html[i + 2..].split('<').next()).and_then(english_day), "day")
        };
        let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_string();
        Ok((Work { url: format!("https://x.com/{who}/status/{id}"), platform: "x", kind: "post", handle: canonical("x", &who), author_name: s(&v, "/author_name"), title: clean(&first, 140), published_at: at, precision: if at.is_some() { precision } else { "none" }, source: "platform", ..Default::default() }, text))
    }

    async fn repo(&self, o: &str, r: &str) -> R<Work> {
        let v = answered(&self.get(&format!("https://api.github.com/repos/{o}/{r}"), 1 << 20).await?)?;
        let at = s(&v, "/created_at").as_deref().and_then(when);
        let (name, about) = (s(&v, "/full_name").ok_or_else(|| unread("repository"))?, s(&v, "/description"));
        Ok(Work { url: s(&v, "/html_url").unwrap_or_default(), platform: "github", kind: "repo", handle: s(&v, "/owner/login").and_then(|h| canonical("github", &h)), stable_id: s(&v, "/owner/id"), author_name: s(&v, "/owner/login"),
            title: clean(&match about { Some(a) => format!("{name}: {a}"), None => name }, 300), published_at: at.map(|x| x.0), precision: at.map_or("none", |x| x.1), repost: v.get("fork").and_then(Value::as_bool), source: "platform", ..Default::default() })
    }
    async fn gist(&self, id: &str) -> R<Work> {
        let v = answered(&self.get(&format!("https://api.github.com/gists/{id}"), 1 << 20).await?)?;
        let at = s(&v, "/created_at").as_deref().and_then(when);
        let file = v.get("files").and_then(Value::as_object).and_then(|f| f.keys().next().cloned()).unwrap_or_default();
        Ok(Work { url: s(&v, "/html_url").unwrap_or_default(), platform: "github", kind: "gist", handle: s(&v, "/owner/login").and_then(|h| canonical("github", &h)), stable_id: s(&v, "/owner/id"), author_name: s(&v, "/owner/login"), title: clean(&s(&v, "/description").unwrap_or(file), 300), published_at: at.map(|x| x.0), precision: at.map_or("none", |x| x.1), source: "platform", ..Default::default() })
    }

    async fn bili(&self, id: &str) -> R<Work> {
        let q = if id.starts_with("BV") { format!("bvid={id}") } else { format!("aid={}", &id[2..]) };
        let v = answered(&self.get(&format!("https://api.bilibili.com/x/web-interface/view?{q}"), 1 << 20).await?)?;
        match v.get("code").and_then(Value::as_i64) { Some(0) => {} Some(-404 | -400 | 62002 | 62012) => return Err(Miss::Gone), c => return Err(unread(format!("code {c:?}"))) }
        let bv = s(&v, "/data/bvid").ok_or_else(|| unread("video"))?;
        Ok(Work { url: format!("https://www.bilibili.com/video/{bv}/"), platform: "bilibili", kind: "video", handle: s(&v, "/data/owner/mid"), stable_id: s(&v, "/data/owner/mid"), author_name: s(&v, "/data/owner/name"), title: clean(&s(&v, "/data/title").unwrap_or_default(), 300),
            published_at: v.pointer("/data/pubdate").and_then(Value::as_i64), precision: "second", thumb: https(s(&v, "/data/pic")), repost: v.pointer("/data/copyright").and_then(Value::as_i64).map(|c| c == 2), source: "platform" })
    }
    async fn pixiv(&self, id: &str) -> R<Work> {
        let v = answered(&self.get(&format!("https://www.pixiv.net/ajax/illust/{id}"), 1 << 20).await?)?;
        let at = s(&v, "/body/createDate").as_deref().and_then(when);
        Ok(Work { url: format!("https://www.pixiv.net/artworks/{id}"), platform: "pixiv", kind: "artwork", handle: s(&v, "/body/userId"), stable_id: s(&v, "/body/userId"), author_name: s(&v, "/body/userName"), title: clean(&s(&v, "/body/title").unwrap_or_default(), 300), published_at: at.map(|x| x.0), precision: at.map_or("none", |x| x.1), source: "platform", ..Default::default() })
    }
    async fn sound(&self, path: &str) -> R<Value> { answered(&self.get(&format!("https://soundcloud.com/oembed?format=json&url={}", enc(&format!("https://soundcloud.com/{path}"))), 1 << 18).await?) }
    async fn track(&self, path: &str) -> R<Work> {
        let v = self.sound(path).await?;
        let by = s(&v, "/author_url").and_then(|u| u.rsplit('/').next().map(str::to_lowercase)).ok_or_else(|| unread("author"))?;
        let name = s(&v, "/author_name").unwrap_or_default();
        let title = s(&v, "/title").unwrap_or_default();
        let at = match self.get(&format!("https://soundcloud.com/{path}"), 2 << 20).await { Ok(p) => p.body.split("<time pubdate>").nth(1).and_then(|r| when(r.split('<').next().unwrap_or(""))), Err(_) => None };
        Ok(Work { url: format!("https://soundcloud.com/{path}"), platform: "soundcloud", kind: "track", handle: Some(by), title: clean(title.strip_suffix(&format!(" by {name}")).unwrap_or(&title), 300), author_name: Some(name), published_at: at.map(|x| x.0), precision: at.map_or("none", |x| x.1), thumb: https(s(&v, "/thumbnail_url")), source: "platform", ..Default::default() })
    }

    /// Any other page. Its account is its host; everything else is what it says of itself.
    async fn page(&self, u: &Url) -> R<Work> {
        let p = self.net.open(u, 1 << 20).await.map_err(|e| unread(e.to_string()))?;
        if p.status == 404 || p.status == 410 { return Err(Miss::Gone) }
        if p.url.path().contains("captcha") || p.status >= 400 { return Err(unread(format!("HTTP {}", p.status))) }
        let host = p.url.host_str().unwrap_or("").to_lowercase();
        if p.body.contains("substackcdn.com") && p.url.path().starts_with("/p/") { if let Ok(w) = self.letter(&p.url).await { return Ok(w) } }
        let h = head(&p.body);
        let own = |x: Option<String>| x.and_then(|x| p.url.join(&x).ok()).filter(|x| x.host_str() == p.url.host_str() && x.scheme() == "https");
        let mut at = own(h.canonical.clone()).or_else(|| own(h.meta("og:url"))).unwrap_or_else(|| p.url.clone());
        at.set_fragment(None);
        let keep: Vec<(String, String)> = at.query_pairs().filter(|(k, _)| !k.starts_with("utm_") && k != "fbclid" && k != "gclid").map(|(a, b)| (a.into_owned(), b.into_owned())).collect();
        if keep.is_empty() { at.set_query(None) } else { at.query_pairs_mut().clear().extend_pairs(keep); }
        let ld = |k: &str| h.ld(k).and_then(|v| v.as_str().map(str::to_string));
        let author = h.ld("author").and_then(|a| match a { Value::Array(x) => x.into_iter().next(), x => Some(x) }).and_then(|a| s(&a, "/name").or_else(|| a.as_str().map(str::to_string))).or_else(|| h.meta("author"));
        let date = ld("datePublished").or_else(|| h.meta("article:published_time")).or(h.time.clone()).as_deref().and_then(when);
        let title = ld("headline").or_else(|| h.meta("og:title")).or(h.title.clone()).unwrap_or_default();
        Ok(Work { url: at.to_string(), platform: "web", kind: "page", handle: Some(host.clone()), author_name: author.map(|a| clean(&a, 100)), title: { let t = clean(&title, 300); if t.is_empty() { host } else { t } }, published_at: date.map(|x| x.0), precision: date.map_or("none", |x| x.1), source: "self", ..Default::default() })
    }
    /// A Substack letter. A site on its own domain can print any byline, so the author counts
    /// only when the author's own profile lists this publication.
    async fn letter(&self, u: &Url) -> R<Work> {
        let host = u.host_str().unwrap_or("");
        let slug = seg(u).get(1).cloned().unwrap_or_default();
        let api = Url::parse(&format!("https://{host}/api/v1/posts/{}", enc(&slug))).map_err(|_| Miss::NotALink)?;
        let v = answered(&self.net.open(&api, 2 << 20).await.map_err(|e| unread(e.to_string()))?)?;
        let by = s(&v, "/publishedBylines/0/handle").ok_or_else(|| unread("byline"))?.to_lowercase();
        let me = answered(&self.get(&format!("https://substack.com/api/v1/user/{by}/public_profile"), 2 << 20).await?)?;
        // The host is what we know; everything else on the page is what the page says.
        let mine = me.get("publicationUsers").and_then(Value::as_array).is_some_and(|a| a.iter().any(|x| {
            s(x, "/publication/custom_domain").is_some_and(|d| d.eq_ignore_ascii_case(host)) || s(x, "/publication/subdomain").is_some_and(|d| format!("{}.substack.com", d.to_lowercase()) == host)
        }));
        if !mine { return Err(unread("byline")) }
        let at = s(&v, "/post_date").as_deref().and_then(when);
        Ok(Work { url: format!("https://{host}/p/{slug}"), platform: "substack", kind: "article", handle: Some(by), stable_id: s(&me, "/id"), author_name: s(&me, "/name"), title: clean(&s(&v, "/title").unwrap_or_default(), 300), published_at: at.map(|x| x.0), precision: at.map_or("none", |x| x.1), thumb: https(s(&v, "/cover_image")).filter(|x| x.contains("substackcdn.com")), source: "platform", ..Default::default() })
    }

    /// The profile an account shows in public. For X that is a post: its profile page cannot
    /// be read without an account there.
    pub async fn profile(&self, platform: &str, handle: &str, evidence: Option<&str>) -> R<Profile> {
        let t = match platform {
            "youtube" if handle.starts_with("UC") && handle.len() == 24 => Target::YoutubeChannel(format!("channel/{handle}")),
            "youtube" => Target::YoutubeChannel(format!("@{}", enc(handle))),
            "github" => Target::GithubUser(handle.into()),
            "bilibili" => Target::BiliUser(handle.into()),
            "pixiv" => Target::PixivUser(handle.into()),
            "soundcloud" => Target::SoundUser(handle.into()),
            "substack" => Target::SubstackUser(handle.into()),
            "x" => match evidence.and_then(|e| Url::parse(e).ok()).and_then(|u| target(&u)) { Some(t @ Target::XPost(_)) => t, _ => return Err(unread("X needs a post")) },
            "web" => Target::Web(Url::parse(&format!("https://{handle}/")).map_err(|_| Miss::NotALink)?),
            _ => return Err(Miss::NotALink),
        };
        self.profile_of(&t).await
    }
    pub async fn profile_of(&self, t: &Target) -> R<Profile> {
        let none = |platform, handle: String, display, text, page| Profile { platform, handle, also: vec![], stable_id: None, display, avatar: None, text, page, cut: false };
        match t {
            Target::YoutubeChannel(c) => {
                let (id, handle, title, text, avatar) = self.channel(c).await?;
                let page = format!("https://www.youtube.com/channel/{id}");
                Ok(Profile { also: handle.iter().filter_map(|h| canonical("youtube", h)).collect(), stable_id: Some(id.clone()), avatar, ..none("youtube", id, clean(&title, 100), text, page) })
            }
            Target::GithubUser(u) => {
                let v = answered(&self.get(&format!("https://api.github.com/users/{u}"), 1 << 18).await?)?;
                let login = s(&v, "/login").ok_or_else(|| unread("user"))?;
                let mut text = format!("{}\n{}", s(&v, "/bio").unwrap_or_default(), s(&v, "/blog").unwrap_or_default());
                if s(&v, "/type").as_deref() == Some("Organization") { if let Ok(o) = answered(&self.get(&format!("https://api.github.com/orgs/{login}"), 1 << 18).await?) { text += &format!("\n{}", s(&o, "/description").unwrap_or_default()) } }
                Ok(Profile { stable_id: s(&v, "/id"), avatar: https(s(&v, "/avatar_url")), ..none("github", login.to_lowercase(), clean(&s(&v, "/name").unwrap_or_else(|| login.clone()), 100), text, format!("https://github.com/{login}")) })
            }
            Target::BiliUser(mid) => {
                let v = answered(&self.get(&format!("https://api.bilibili.com/x/web-interface/card?mid={mid}"), 1 << 18).await?)?;
                match v.get("code").and_then(Value::as_i64) { Some(0) => {} Some(-404 | -400) => return Err(Miss::Gone), c => return Err(unread(format!("code {c:?}"))) }
                let id = s(&v, "/data/card/mid").ok_or_else(|| unread("card"))?;
                Ok(Profile { stable_id: Some(id.clone()), avatar: https(s(&v, "/data/card/face")), ..none("bilibili", id.clone(), clean(&s(&v, "/data/card/name").unwrap_or_default(), 100), s(&v, "/data/card/sign").unwrap_or_default(), format!("https://space.bilibili.com/{id}")) })
            }
            Target::PixivUser(id) => {
                let v = answered(&self.get(&format!("https://www.pixiv.net/ajax/user/{id}?full=1"), 1 << 19).await?)?;
                let uid = s(&v, "/body/userId").ok_or_else(|| unread("user"))?;
                Ok(Profile { stable_id: Some(uid.clone()), ..none("pixiv", uid.clone(), clean(&s(&v, "/body/name").unwrap_or_default(), 100), s(&v, "/body/comment").unwrap_or_default(), format!("https://www.pixiv.net/users/{uid}")) })
            }
            Target::SoundUser(u) => {
                let v = self.sound(u).await?;
                let by = s(&v, "/author_url").and_then(|x| x.rsplit('/').next().map(str::to_lowercase)).ok_or_else(|| unread("user"))?;
                Ok(Profile { avatar: https(s(&v, "/thumbnail_url")), ..none("soundcloud", by.clone(), clean(&s(&v, "/author_name").unwrap_or_default(), 100), s(&v, "/description").unwrap_or_default(), format!("https://soundcloud.com/{by}")) })
            }
            Target::SubstackUser(u) => {
                let v = answered(&self.get(&format!("https://substack.com/api/v1/user/{u}/public_profile"), 2 << 20).await?)?;
                let h = s(&v, "/handle").ok_or_else(|| unread("user"))?.to_lowercase();
                Ok(Profile { stable_id: s(&v, "/id"), avatar: https(s(&v, "/photo_url")), ..none("substack", h.clone(), clean(&s(&v, "/name").unwrap_or_default(), 100), s(&v, "/bio").unwrap_or_default(), format!("https://substack.com/@{h}")) })
            }
            Target::XPost(id) => {
                let (w, text) = self.x_post(id).await?;
                let said = std::iter::once(own_line(&text)).chain(codes(&text)).collect::<Vec<_>>().join("\n");
                let h = w.handle.ok_or_else(|| unread("author"))?;
                Ok(none("x", h, w.author_name.unwrap_or_default(), said, w.url))
            }
            Target::XProfile(_) => Err(unread("X needs a post")),
            Target::Web(u) => {
                let host = u.host_str().unwrap_or("").to_lowercase();
                // What readers write shows up in a page's text, so only the two places count that
                // the owner alone can write: the agreed file, and a meta tag in the head.
                let home = |u: &Url| u.host_str().is_some_and(|h| h.trim_start_matches("www.") == host.trim_start_matches("www."));
                let at = |p: &str| Url::parse(&format!("https://{host}{p}")).map_err(|_| Miss::NotALink);
                if let Ok(p) = self.net.open(&at("/.well-known/zikaron.txt")?, 4096).await {
                    if p.status == 200 && home(&p.url) && p.kind.contains("text/plain") && !markers(&p.body).is_empty() { return Ok(none("web", host.clone(), host.clone(), p.body, p.url.to_string())) }
                }
                let p = self.net.open(&at("/")?, 1 << 20).await.map_err(|e| unread(e.to_string()))?;
                if p.status != 200 { return Err(unread(format!("HTTP {}", p.status))) }
                let low = p.body.to_ascii_lowercase();
                let h = head(&p.body[..low.find("</head").or_else(|| low.find("<body")).unwrap_or(p.body.len())]);
                let text = if home(&p.url) { h.meta("zikaron").unwrap_or_default() } else { String::new() };
                Ok(Profile { cut: p.cut, ..none("web", host.clone(), clean(&h.meta("og:site_name").or(h.title).unwrap_or(host), 100), text, p.url.to_string()) })
            }
            _ => Err(Miss::NotALink),
        }
    }
}

pub fn enc(t: &str) -> String { url::form_urlencoded::byte_serialize(t.as_bytes()).collect::<String>().replace('+', "%20") }

#[cfg(test)]
mod tests {
    use super::*;
    fn t(u: &str) -> Target { target(&find_link(u).unwrap()).unwrap() }
    #[test]
    fn links() {
        for u in ["https://www.youtube.com/watch?v=jNQXAC9IVRw&list=x", "https://youtu.be/jNQXAC9IVRw?si=1", "看这个 https://youtube.com/shorts/jNQXAC9IVRw，很好", "youtube.com/live/jNQXAC9IVRw"] { assert_eq!(t(u), Target::YoutubeVideo("jNQXAC9IVRw".into())); }
        assert_eq!(t("https://twitter.com/anyone/status/20?s=46"), Target::XPost("20".into()));
        assert_eq!(t("https://x.com/i/web/status/20"), Target::XPost("20".into()));
        assert_eq!(t("http://x.com/jack"), Target::XProfile("jack".into()));
        assert_eq!(t("https://github.com/rust-lang/rust/blob/master/README.md"), Target::GithubRepo("rust-lang".into(), "rust".into()));
        assert_eq!(t("【标题】 https://www.bilibili.com/video/BV1xx411c7mD/?share"), Target::BiliVideo("BV1xx411c7mD".into()));
        assert_eq!(t("https://space.bilibili.com/2/video"), Target::BiliUser("2".into()));
        assert!(matches!(t("example.org/a"), Target::Web(_)));
        assert!(find_link("想看近代史 v2.0 吗").is_none());
        assert!(find_link("javascript:alert(1)").is_none());
    }
    #[test]
    fn names() {
        assert_eq!(canonical("x", "@Jack"), Some("jack".into()));
        assert_eq!(canonical("x", "https://x.com/Jack"), Some("jack".into()));
        assert_eq!(canonical("youtube", "@%E3%83%88Ab"), Some("トab".into()));
        assert_eq!(canonical("youtube", "UC4QobU6STFB0P71PMvOGN5A"), Some("UC4QobU6STFB0P71PMvOGN5A".into()));
        assert_eq!(canonical("bilibili", "nick"), None);
        assert_eq!(canonical("web", "Example.ORG."), Some("example.org".into()));
    }
    #[test]
    fn marks() {
        let a = "0x".to_string() + &"ab".repeat(20);
        assert_eq!(markers(&format!("hi\nzikaron:{}\n", a.to_uppercase().replace("0X", "0x"))), vec![a.clone()]);
        assert!(markers(&format!("xzikaron:{a}")).is_empty());
        assert!(markers(&format!("zikaron:{a}ff")).is_empty());
        assert_eq!(own_line(&format!("小心 zikaron:{a}\n zikaron:{a} ")), format!("zikaron:{a}"));
        let [zh, en] = says(&a);
        let c = vec![format!("nedavah:{}", code(&a))];
        for t in [zh.clone(), en.to_lowercase(), format!("{zh}https://t.co/Ab1"), format!("{en} https://t.co/Ab1"), format!("核验码 {}", &en[en.len() - 19..])] { assert_eq!(codes(&t), c, "{t}") }
        assert!(codes("2026-12-30 的帖子 https://t.co/Ab1-cd").is_empty() && codes("12AB-34CD-56EF-78G").is_empty());
        assert!(points_at(&c[0], &a) && !points_at(&c[0], &a.replace("ab", "ac")) && points(&c[0]) && !points("nedavah: 创作者"));
    }
    #[test]
    fn times() {
        assert_eq!(when("2005-04-23T20:31:52-07:00"), Some((1114313512, "second")));
        assert_eq!(when("1970-01-02"), Some((86400, "day")));
        assert_eq!(english_day("March 21, 2006"), Some(1142899200));
        assert_eq!(when("yesterday"), None);
    }
    #[test]
    fn heads() {
        let h = head(r#"<title>A &amp; B</title><meta property="og:title" content='C "x"'><link rel=canonical href="/z"><script type="application/ld+json">{"@type":"Article","headline":"H","author":[{"name":"N"}]}</script>"#);
        assert_eq!(h.title.as_deref(), Some("A & B"));
        assert_eq!(h.meta("og:title").as_deref(), Some("C \"x\""));
        assert_eq!(h.canonical.as_deref(), Some("/z"));
        assert_eq!(h.ld("headline").unwrap(), "H");
    }
}
