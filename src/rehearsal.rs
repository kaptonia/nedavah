//! A site for rehearsals on test networks: the ordinary site with three things beside it. Made-up
//! platform accounts that answer in each platform's own shape (what they do not know is asked of the
//! real one); an export of what the site holds, behind a token; and windows of a listing counted in
//! minutes. None of these paths exists on another site, and with a `[rehearsal]` table the server
//! refuses to start beside a main network.
//!
//! The export carries no name, message, words or delivery address.
use crate::db::now;
use crate::error::{self as err, Api};
use crate::web::S;
use crate::App;
use anyhow::{Context, Result};
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap};
use axum::Json;
use rusqlite::types::ValueRef;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use url::Url;

#[derive(Default, Serialize, Deserialize)]
struct Kept { accounts: Vec<Account>, works: Vec<Made>, pages: BTreeMap<String, Sheet> }
#[derive(Clone, Serialize, Deserialize)]
struct Account { platform: String, handle: String, id: String, name: String, #[serde(default)] text: String }
#[derive(Clone, Serialize, Deserialize)]
struct Made { platform: String, id: String, by: String, text: String, at: i64 }
#[derive(Clone, Serialize, Deserialize)]
struct Sheet { kind: String, body: String }

/// The made-up accounts and what they published, in one file beside the database.
pub struct Stage { at: PathBuf, kept: Mutex<Kept> }

type Page = (u16, &'static str, String);
const HTML: &str = "text/html; charset=utf-8";
fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn js(v: Value) -> Option<Page> { Some((200, "application/json", v.to_string())) }
/// JSON inside a script: nothing in it may end the script.
fn script(name: &str, v: Value) -> Option<Page> { Some((200, HTML, format!("<script>var {name} = {};</script>", v.to_string().replace('<', "\\u003c")))) }
fn iso(t: i64) -> String { akhuzan_market::db::iso(t) }

impl Stage {
    pub fn open(at: PathBuf) -> Result<Stage> {
        let kept = match std::fs::read(&at) { Ok(b) => serde_json::from_slice(&b).with_context(|| at.display().to_string())?, Err(e) if e.kind() == std::io::ErrorKind::NotFound => Kept::default(), Err(e) => return Err(e.into()) };
        Ok(Stage { at, kept: Mutex::new(kept) })
    }
    fn change<T>(&self, f: impl FnOnce(&mut Kept) -> Api<T>) -> Api<T> {
        let mut k = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let v = f(&mut k)?;
        let new = self.at.with_extension("new");
        std::fs::write(&new, serde_json::to_vec_pretty(&*k).map_err(anyhow::Error::from)?).and_then(|_| std::fs::rename(&new, &self.at)).map_err(anyhow::Error::from)?;
        Ok(v)
    }
    /// What the platform would answer, or `None` when nothing made up stands at that address.
    pub fn page(&self, u: &Url) -> Option<Page> {
        let k = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let (host, path) = (u.host_str()?, u.path());
        if let Some(s) = k.pages.get(&format!("{host}{path}")) { return Some((200, if s.kind == "text" { "text/plain; charset=utf-8" } else { HTML }, s.body.clone())) }
        let q = |n: &str| u.query_pairs().find(|(a, _)| a == n).map(|(_, v)| v.into_owned()).unwrap_or_default();
        let seg: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let (s0, s1, s2) = (seg.first().copied().unwrap_or(""), seg.get(1).copied().unwrap_or(""), seg.get(2).copied().unwrap_or(""));
        let by = |p: &str, h: &str| k.accounts.iter().find(|a| a.platform == p && (a.handle.eq_ignore_ascii_case(h) || a.id == h));
        let work = |p: &str, i: &str| k.works.iter().find(|w| w.platform == p && w.id == i).and_then(|w| Some((w, by(p, &w.by)?)));
        match host {
            "www.youtube.com" if s0 == "watch" => { let (w, a) = work("youtube", &q("v"))?; script("ytInitialPlayerResponse", json!({"videoDetails": {"videoId": w.id, "title": w.text, "channelId": a.id, "author": a.name}, "microformat": {"playerMicroformatRenderer": {"externalChannelId": a.id, "ownerChannelName": a.name, "publishDate": iso(w.at)}}})) }
            "www.youtube.com" => { let a = by("youtube", if s0 == "channel" { s1 } else { s0.strip_prefix('@')? })?; script("ytInitialData", json!({"metadata": {"channelMetadataRenderer": {"title": a.name, "description": a.text, "externalId": a.id, "vanityChannelUrl": format!("http://www.youtube.com/@{}", a.handle)}}})) }
            "publish.x.com" => {
                let at = q("url"); let i: String = at.split("/status/").nth(1)?.chars().take_while(char::is_ascii_digit).collect();
                let (w, a) = work("x", &i)?;
                // As X does: every address becomes a short one of its own, and line ends before one are dropped.
                let words = esc(&w.text).split('\n').map(|l| l.split(' ').map(|t| if t.starts_with("https://") || t.starts_with("http://") { let s = format!("https://t.co/{}", &akhuzan_market::crypto::hex_encode(&akhuzan_market::crypto::sha256(t.as_bytes()))[..10]); format!("<a href=\"{s}\">{s}</a>") } else { t.to_string() }).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("<br>").replace("<br><a ", " <a ");
                js(json!({"url": format!("https://x.com/{}/status/{i}", a.handle), "author_name": a.name, "author_url": format!("https://x.com/{}", a.handle), "html": format!("<blockquote class=\"twitter-tweet\"><p lang=\"zh\" dir=\"ltr\">{words}</p>&mdash; {} (@{}) <a href=\"#\">January 1, 2027</a></blockquote>\n\n", esc(&a.name), a.handle)}))
            }
            "api.github.com" if s0 == "users" => { let a = by("github", s1)?; js(json!({"login": a.handle, "id": a.id.parse::<u64>().unwrap_or(0), "bio": a.text, "blog": "", "name": a.name, "avatar_url": "", "type": "User"})) }
            "api.github.com" if s0 == "repos" => { let (w, a) = work("github", &format!("{s1}/{s2}"))?; js(json!({"full_name": w.id, "html_url": format!("https://github.com/{}", w.id), "description": w.text, "created_at": iso(w.at), "fork": false, "owner": {"login": a.handle, "id": a.id.parse::<u64>().unwrap_or(0)}})) }
            "api.bilibili.com" if path.ends_with("/view") => { let (w, a) = work("bilibili", &q("bvid"))?; js(json!({"code": 0, "data": {"bvid": w.id, "title": w.text, "pubdate": w.at, "pic": "", "copyright": 1, "owner": {"mid": a.id.parse::<u64>().unwrap_or(0), "name": a.name, "face": ""}}})) }
            "api.bilibili.com" if path.ends_with("/card") => { let a = by("bilibili", &q("mid"))?; js(json!({"code": 0, "data": {"card": {"mid": a.id, "name": a.name, "sign": a.text, "face": ""}}})) }
            "www.pixiv.net" if s1 == "illust" => { let (w, a) = work("pixiv", s2)?; js(json!({"error": false, "body": {"title": w.text, "userId": a.id, "userName": a.name, "createDate": iso(w.at)}})) }
            "www.pixiv.net" if s1 == "user" => { let a = by("pixiv", s2)?; js(json!({"error": false, "body": {"userId": a.id, "name": a.name, "comment": a.text}})) }
            _ => {
                let a = by("web", host)?;
                if path == "/.well-known/zikaron.txt" { return Some(if a.text.is_empty() { (404, "text/plain", String::new()) } else { (200, "text/plain; charset=utf-8", a.text.clone()) }) }
                if path == "/" { return Some((200, HTML, format!("<title>{}</title>", esc(&a.name)))) }
                Some(match k.works.iter().find(|w| w.platform == "web" && w.by == host && w.id == path) { Some(w) => (200, HTML, format!("<title>{0}</title><meta property=\"og:title\" content=\"{0}\"><meta name=\"author\" content=\"{1}\"><meta property=\"article:published_time\" content=\"{2}\">", esc(&w.text), esc(&a.name), iso(w.at))), None => (404, HTML, String::new()) })
            }
        }
    }
}

fn digits(seed: &str, n: usize) -> String { akhuzan_market::crypto::sha256(seed.as_bytes()).iter().map(|b| char::from(b'0' + b % 10)).take(n).collect() }
fn letters(seed: &str, n: usize) -> String { akhuzan_market::crypto::hex_encode(&akhuzan_market::crypto::sha256(seed.as_bytes()))[..n].to_string() }

fn admit(app: &App, h: &HeaderMap) -> Api<()> {
    let r = app.cfg.rehearsal.as_ref().ok_or_else(|| err::missing("page"))?;
    let given = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    if akhuzan_market::crypto::ct_eq(given.as_bytes(), r.token.as_bytes()) { Ok(()) } else { Err(err::auth()) }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Say { platform: String, #[serde(default)] handle: String, #[serde(default)] name: String, #[serde(default)] text: String, #[serde(default)] path: String }

/// `POST /api/rehearsal/platform/<open|bio|post>`: an account appears, writes its page, publishes a work.
pub async fn platform(State(app): S, h: HeaderMap, Path(verb): Path<String>, Json(q): Json<Say>) -> Api<Json<Value>> {
    admit(&app, &h)?;
    let stage = app.stage.as_ref().ok_or_else(|| err::missing("page"))?;
    let p = q.platform.as_str();
    if !["youtube", "x", "github", "bilibili", "pixiv", "web"].contains(&p) { return Err(err::form("platform: youtube, x, github, bilibili, pixiv or web")) }
    let (handle, t) = (q.handle.trim().trim_start_matches('@').to_string(), now());
    let home = |a: &Account| match p { "web" => format!("https://{}", a.handle), "youtube" => format!("https://www.youtube.com/@{}", a.handle), "bilibili" => format!("https://space.bilibili.com/{}", a.id), "pixiv" => format!("https://www.pixiv.net/users/{}", a.id), "x" => format!("https://x.com/{}", a.handle), _ => format!("https://github.com/{}", a.handle) };
    stage.change(|k| {
        let found = k.accounts.iter().position(|a| a.platform == p && (a.handle.eq_ignore_ascii_case(&handle) || a.id == handle));
        match (verb.as_str(), found) {
            ("open", Some(_)) => Err(err::form("there is such an account already")),
            ("open", None) => {
                let seed = format!("{p} {handle} {} {t}", k.accounts.len());
                // Numbers far above any the platforms have given out, so that no real person's page is hidden.
                let n = format!("99{}", digits(&seed, 11));
                let handle = match p { "bilibili" | "pixiv" => n.clone(), _ if handle.is_empty() => format!("rehearsal{}", digits(&seed, 6)), _ => handle.clone() };
                let handle = if p == "web" && !handle.contains('.') { format!("{handle}.example") } else { handle };
                let fine = match p { "web" => handle.ends_with(".example") && handle.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-.".contains(&b)), "x" => handle.len() <= 15 && handle.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'), _ => handle.len() <= 39 && handle.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') };
                if !fine { return Err(err::form("handle: letters and digits; for web a name ending in .example")) }
                let a = Account { platform: p.into(), id: if p == "youtube" { format!("UC{}", letters(&seed, 22)) } else { n }, handle, name: if q.name.trim().is_empty() { "演练账号".into() } else { q.name.trim().chars().take(40).collect() }, text: String::new() };
                let out = json!({"platform": p, "handle": a.handle, "id": a.id, "name": a.name, "home": home(&a)});
                k.accounts.push(a); Ok(out)
            }
            (_, None) => Err(err::missing("account")),
            ("bio", Some(i)) => { k.accounts[i].text = q.text.chars().take(4000).collect(); Ok(json!({"home": home(&k.accounts[i])})) }
            ("post", Some(i)) => {
                let (a, seed) = (k.accounts[i].clone(), format!("{} {} {t} {}", q.text, k.accounts[i].id, k.works.len()));
                let (id, url) = match p {
                    // Ids that say when: the site reads the time of a post out of its number.
                    "x" => { let i = ((t as u64 * 1000 - 1_288_834_974_657) << 22) + digits(&seed, 6).parse::<u64>().unwrap_or(0); (i.to_string(), format!("https://x.com/{}/status/{i}", a.handle)) }
                    "youtube" => { let i = letters(&seed, 11); (i.clone(), format!("https://www.youtube.com/watch?v={i}")) }
                    "bilibili" => { let i = format!("BV1{}", letters(&seed, 9)); (i.clone(), format!("https://www.bilibili.com/video/{i}/")) }
                    "pixiv" => { let i = format!("99{}", digits(&seed, 9)); (i.clone(), format!("https://www.pixiv.net/artworks/{i}")) }
                    "github" => { let i = format!("{}/{}", a.handle, if q.path.is_empty() { format!("work-{}", letters(&seed, 6)) } else { q.path.trim_matches('/').into() }); (i.clone(), format!("https://github.com/{i}")) }
                    _ => { let i = if q.path.is_empty() { format!("/{}", letters(&seed, 8)) } else { format!("/{}", q.path.trim_matches('/')) }; (i.clone(), format!("https://{}{i}", a.handle)) }
                };
                if q.text.trim().is_empty() { return Err(err::form("text: what it says")) }
                k.works.push(Made { platform: p.into(), id, by: a.handle.clone(), text: q.text.clone(), at: t });
                Ok(json!({"url": url}))
            }
            _ => Err(err::missing("page")),
        }
    }).map(Json)
}

/// The rows of one reading, each an object named by its columns.
fn rows(c: &rusqlite::Connection, sql: &str) -> rusqlite::Result<Vec<Value>> {
    let mut s = c.prepare(sql)?;
    let names: Vec<String> = s.column_names().into_iter().map(Into::into).collect();
    let r = s.query_map([], |r| {
        let mut o = serde_json::Map::new();
        for (i, n) in names.iter().enumerate() { o.insert(n.clone(), match r.get_ref(i)? { ValueRef::Integer(v) => json!(v), ValueRef::Text(t) => json!(String::from_utf8_lossy(t)), _ => Value::Null }); }
        Ok(Value::Object(o))
    })?.collect();
    r
}

/// `GET /api/rehearsal/state`: everything the site holds that a check may want.
pub async fn state(State(app): S, h: HeaderMap) -> Api<Json<Value>> {
    admit(&app, &h)?;
    let mut o = app.db.run(|c| {
        let count = |t: &str| c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0));
        Ok(json!({
            "counts": {"accounts": count("accounts")?, "works": count("works")?, "comments": count("comments")?, "talks": count("talks")?, "messages": count("messages")?, "notices": count("notices")?, "reports": count("reports")?},
            "identities": rows(c, "SELECT root, read_at readAt, error FROM roots ORDER BY seen_at")?,
            "bindings": rows(c, "SELECT root, platform, handle, state, checked_at checkedAt, ok_at okAt FROM bindings ORDER BY root, platform")?,
            "works": rows(c, "SELECT id, url, platform, kind, source, added_at at, gone_at goneAt FROM works ORDER BY added_at")?,
            "records": rows(c, "SELECT work, root, entry, seq, content, state FROM records ORDER BY work, seq")?,
            "grants": rows(c, "SELECT work, badge, state, origin, at FROM grants ORDER BY at")?,
            "supports": rows(c, "SELECT id, root, work, project, chain, tx, block, payer, to_address toAddress, value, seen, state, at FROM supports ORDER BY id")?,
            "subscriptions": rows(c, "SELECT id, root, chain, payer, to_address toAddress, amount, state, reason, months, end_month endMonth, last_month lastMonth, paid_at paidAt, tx FROM subs ORDER BY began")?,
            "charges": rows(c, "SELECT sub, month, tx FROM charges ORDER BY month")?,
            "projects": rows(c, "SELECT id, root, open, price FROM projects")?,
            "shops": rows(c, "SELECT root, open, panel, at FROM shops ORDER BY at")?,
            "receipts": rows(c, "SELECT chain, order_address orderAddress, terms, seller, amount, open_by openBy, at, paid_at paidAt, opened FROM receipts ORDER BY at")?,
            "readTo": rows(c, "SELECT name, block FROM looked ORDER BY name")?,
            "noticesByKind": rows(c, "SELECT kind, count(*) count, max(at) last FROM notices GROUP BY kind")?,
        }))
    })?;
    let (orders, items) = crate::shop::held(&app);
    let mut chains = Vec::new();
    for c in &app.chains { let head = c.rpc.block_number().await; chains.push(json!({"id": c.cfg.id, "name": c.cfg.name_en, "head": head.as_ref().ok(), "error": head.as_ref().err().map(|e| e.to_string())})); }
    o["orders"] = json!(orders); o["items"] = json!(items); o["chains"] = json!(chains); o["shopChains"] = json!(crate::shop::read_to(&app).await);
    o["now"] = json!(iso(now())); o["site"] = json!(app.cfg.origin); o["version"] = json!(env!("CARGO_PKG_VERSION"));
    o["commit"] = json!(app.cfg.web.parent().and_then(|p| std::fs::read_to_string(p.join("commit")).ok()).map(|s| s.trim().to_string()));
    o["zikaronWeb"] = json!(app.cfg.zikaron.as_ref().filter(|z| z.there()).map(|z| &z.origin));
    o["guild"] = json!(app.cfg.guild.address); o["monthly"] = json!(app.cfg.chains.iter().map(|c| c.monthly.clone()).collect::<Vec<_>>());
    Ok(Json(o))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn made_up_pages_keep_to_their_shapes() {
        let s = Stage { at: std::env::temp_dir().join("none"), kept: Mutex::new(Kept { accounts: vec![Account { platform: "youtube".into(), handle: "maker".into(), id: "UCabc".into(), name: "甲</script>".into(), text: "zikaron:0x1".into() }, Account { platform: "web".into(), handle: "a.example".into(), id: "1".into(), name: "乙".into(), text: String::new() }, Account { platform: "x".into(), handle: "x1".into(), id: "2".into(), name: "丙".into(), text: String::new() }], works: vec![Made { platform: "x".into(), id: "77".into(), by: "x1".into(), text: "看\nhttps://nedavah.xyz/a".into(), at: 1_800_000_000 }], pages: BTreeMap::new() }) };
        let at = |u: &str| s.page(&Url::parse(u).unwrap());
        let y = at("https://www.youtube.com/@Maker").unwrap();
        assert!(y.2.contains("zikaron:0x1") && y.2.matches("</script>").count() == 1);
        assert_eq!(at("https://a.example/.well-known/zikaron.txt").unwrap().0, 404);
        assert!(at("https://publish.x.com/oembed?url=https%3A%2F%2Fx.com%2Fx1%2Fstatus%2F77").unwrap().2.contains("https://t.co/"));
        assert!(at("https://api.github.com/users/someone").is_none() && at("https://example.org/").is_none());
    }
}
