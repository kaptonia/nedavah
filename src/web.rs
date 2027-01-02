//! Routes, headers, who is asking, static files, the live stream.
use crate::db::{now, now_ms};
use crate::error::{self as err, Api, ApiError};
use crate::{accounts, arbiters, card, carry, badges, chat, comments, company, grants, members, moderation, monthly, notes, posts, projects, receipts, shop, terms, support, works, App};
use akhuzan_market::crypto::{hex_encode, sha256};
use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, Request, State};
use axum::http::{header, request::Parts, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use base64::Engine;
use futures_util::stream;
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub type S = State<Arc<App>>;

/// The signed-in account.
pub struct Me(pub String);
/// The signed-in account, if any.
pub struct Maybe(pub Option<String>);

pub fn token_hash(t: &str) -> Vec<u8> { sha256(t.as_bytes()).to_vec() }

fn session(app: &App, h: &HeaderMap) -> Option<String> {
    let t = h.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")?;
    by_token(app, t)
}
fn by_token(app: &App, t: &str) -> Option<String> {
    app.db.run(|c| {
        let a: Option<String> = c.query_row("SELECT s.address FROM sessions s JOIN accounts a ON a.address=s.address WHERE s.token=? AND s.expires_at>?", rusqlite::params![token_hash(t), now()], |r| r.get(0)).optional()?;
        if a.is_some() { c.execute("UPDATE sessions SET expires_at=? WHERE token=? AND expires_at<?", rusqlite::params![now() + 30 * 86400, token_hash(t), now() + 29 * 86400])?; }
        Ok(a)
    }).ok().flatten()
}
impl FromRequestParts<Arc<App>> for Me {
    type Rejection = ApiError;
    async fn from_request_parts(p: &mut Parts, app: &Arc<App>) -> Result<Me, ApiError> {
        let a = session(app, &p.headers).ok_or_else(err::auth)?;
        let off: bool = app.db.run(|c| c.query_row("SELECT suspended FROM accounts WHERE address=?", [&a], |r| r.get(0)))?;
        if off && p.method != Method::GET { return Err(err::coded(403, "E_SUSPENDED")) }
        Ok(Me(a))
    }
}
impl FromRequestParts<Arc<App>> for Maybe {
    type Rejection = Infallible;
    async fn from_request_parts(p: &mut Parts, app: &Arc<App>) -> Result<Maybe, Infallible> {
        // A suspended account reads as before; what it sends counts as sent by nobody.
        let writes = p.method != Method::GET && !p.uri.path().ends_with("/live");
        Ok(Maybe(session(app, &p.headers).filter(|a| !writes || !app.db.run(|c| c.query_row("SELECT suspended FROM accounts WHERE address=?", [a], |r| r.get::<_, bool>(0))).unwrap_or(false))))
    }
}

// ---------- limits

#[derive(Default)]
pub struct Limits(Mutex<HashMap<(String, &'static str), (i64, u32)>>);
impl Limits {
    /// Counts one use of `what` by `who`; false when over `most` within the minute.
    pub fn take(&self, who: &str, what: &'static str, most: u32) -> bool {
        let m = now() / 60;
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if g.len() > 50_000 { g.retain(|_, v| v.0 == m || v.0 == -(now() / 86_400)) }
        let e = g.entry((who.to_string(), what)).or_insert((m, 0));
        if e.0 != m { *e = (m, 0) }
        e.1 += 1;
        e.1 <= most
    }
    /// The same over a day. Kept beside the minutes, below zero.
    pub fn take_day(&self, who: &str, what: &'static str, most: u32) -> bool {
        let d = -(now() / 86_400);
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let e = g.entry((who.to_string(), what)).or_insert((d, 0));
        if e.0 != d { *e = (d, 0) }
        e.1 += 1;
        e.1 <= most
    }
}
pub fn limit(app: &App, who: &str, what: &'static str, most: u32) -> Api<()> { if app.limits.take(who, what, if app.cfg.sample { most * 10 } else { most }) { Ok(()) } else { Err(err::coded(429, "E_RATE")) } }

fn visitor(app: &App, r: &Request) -> String {
    if let Some(h) = &app.cfg.client_ip_header { if let Some(v) = r.headers().get(h.as_str()).and_then(|v| v.to_str().ok()) { return v.to_string() } }
    r.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_string()).unwrap_or_default()
}
async fn guard(State(app): S, mut r: Request, next: Next) -> Response {
    let who = visitor(&app, &r);
    let write = r.method() != Method::GET && r.method() != Method::HEAD;
    let free = r.uri().path().starts_with("/api/shop/images/") && !write;
    // Many people may share one address, a phone network's for instance.
    let most = if write { 300 } else { 1500 } * if app.cfg.sample { 10 } else { 1 };
    r.extensions_mut().insert(Visitor(who.clone()));
    // Eravon's web client hands receipts in and asks for a buyer's own, from its own origin and no other.
    let from = r.headers().get(header::ORIGIN).cloned().filter(|o| r.uri().path().starts_with("/api/shop/receipts") && app.cfg.eravon.as_ref().is_some_and(|e| o == e.origin.as_str()));
    if let (Some(o), true) = (&from, r.method() == Method::OPTIONS) { return crossing(headers(&app, StatusCode::NO_CONTENT.into_response(), true), o.clone()) }
    if r.uri().path().starts_with("/api/") && !free && !app.limits.take(&who, if write { "write" } else { "read" }, most) { let res = headers(&app, err::coded(429, "E_RATE").into_response(), true); return match from { Some(o) => crossing(res, o), None => res } }
    let (api, apart) = (r.uri().path().starts_with("/api/"), r.uri().path() == "/js/apart.js");
    let mut res = headers(&app, next.run(r).await, api);
    if let Some(o) = from { res = crossing(res, o) }
    // Where a reader's own code runs: it reaches no network, no page and nothing kept.
    if apart { res.headers_mut().insert("content-security-policy", HeaderValue::from_static("default-src 'none'; script-src 'unsafe-eval'; connect-src 'none'")); }
    res
}
/// What lets a page of another origin read the answer. Nothing that identifies a reader goes along.
fn crossing(mut res: Response, origin: HeaderValue) -> Response {
    let h = res.headers_mut();
    h.insert("access-control-allow-origin", origin);
    for (k, v) in [("access-control-allow-methods", "POST"), ("access-control-allow-headers", "content-type"), ("access-control-max-age", "600"), ("vary", "origin")] { h.insert(k, HeaderValue::from_static(v)); }
    res
}
#[derive(Clone)]
pub struct Visitor(pub String);

fn headers(app: &App, mut res: Response, api: bool) -> Response {
    let h = res.headers_mut();
    let mut set = |k: &'static str, v: String| { if let Ok(v) = HeaderValue::from_str(&v) { h.insert(k, v); } };
    let mut to: Vec<String> = app.cfg.chains.iter().flat_map(|c| c.browser_rpc.iter()).chain(app.cfg.shops.iter().flat_map(|c| c.browser_rpc.iter())).filter_map(|u| url::Url::parse(u).ok()).map(|u| u.origin().ascii_serialization()).collect();
    if let Some(c) = &app.cfg.control { to.push(c.clone()) }
    to.sort(); to.dedup();
    set("content-security-policy", format!("default-src 'self'; img-src 'self' data: blob: https://i.ytimg.com https://yt3.googleusercontent.com https://yt3.ggpht.com https://avatars.githubusercontent.com https://*.hdslb.com https://i1.sndcdn.com https://substackcdn.com; media-src 'self' blob:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self' {}; base-uri 'none'; form-action 'self'; frame-ancestors 'none'", to.join(" ")));
    set("x-content-type-options", "nosniff".into());
    set("referrer-policy", "same-origin".into());
    set("permissions-policy", "camera=(), microphone=(), geolocation=(), payment=(), usb=()".into());
    set("cross-origin-opener-policy", "same-origin".into());
    if app.cfg.origin.starts_with("https:") { set("strict-transport-security", "max-age=31536000; includeSubDomains".into()) }
    if app.cfg.sample || app.cfg.rehearsal.is_some() { set("x-robots-tag", "noindex, nofollow".into()) }
    if api && !h.contains_key("cache-control") { h.insert("cache-control", HeaderValue::from_static("no-store")); }
    res
}

// ---------- routes

pub fn router(app: Arc<App>) -> Router {
    let api = Router::new()
        .route("/config", get(config))
        .route("/live", post(live))
        .route("/auth/challenge", post(accounts::challenge)).route("/auth/login", post(accounts::login)).route("/auth/logout", post(accounts::logout))
        .route("/me", get(accounts::me).put(accounts::save))
        .route("/me/carry", post(carry::open)).route("/me/carry/{mark}", get(carry::take)).route("/carry/{mark}", get(carry::who).post(carry::leave))
        .route("/me/handle", put(accounts::handle))
        .route("/me/avatar", post(accounts::avatar).delete(accounts::no_avatar))
        .route("/me/notices", get(accounts::notices).post(accounts::notices_read))
        .route("/me/lists", get(accounts::lists)).route("/me/supports", get(accounts::stands))
        .route("/me/authors/{root}", put(accounts::shelve).delete(accounts::unshelve)).route("/me/stream", get(works::stream))
        .route("/me/saves/{work}", put(notes::keep).delete(notes::unkeep)).route("/me/likes/{work}", put(notes::like).delete(notes::unlike))
        .route("/me/blocks/{who}", put(accounts::block).delete(accounts::unblock))
        .route("/me/blocks", get(accounts::blocks))
        .route("/me/identity", post(accounts::identity))
        .route("/handles/{handle}", get(accounts::free))
        .route("/people", get(accounts::people))
        .route("/people/{who}", get(accounts::person))
        .route("/open", post(works::open)).route("/me/account", post(works::whose))
        .route("/works", get(works::directory).post(works::post))
        .route("/works/{id}", get(works::show).put(works::edit).delete(works::withdraw))
        .route("/works/{id}/note", put(notes::write)).route("/works/pictures", post(notes::picture).layer(DefaultBodyLimit::max(16 << 20)))
        .route("/posts", post(posts::make)).route("/posts/{id}", put(posts::edit)).route("/posts/look", post(posts::look))
        .route("/works/{id}/links", post(works::link).delete(works::unlink))
        .route("/works/{id}/comments", get(comments::list).post(comments::add))
        .route("/comments/{id}", delete(comments::remove))
        .route("/works/{id}/records", get(grants::records).post(grants::add_records)).route("/works/{id}/records/{entry}", put(grants::name_record).delete(grants::drop_record)).route("/records/look", post(grants::look))
        .route("/works/{id}/grant", put(grants::set_grant).delete(grants::drop_grant))
        .route("/authors", get(works::authors))
        .route("/authors/{root}", get(works::author))
        .route("/authors/{root}/check", post(works::check))
        .route("/authors/{root}/pay", get(support::pay))
        .route("/authors/{root}/meant", post(projects::meant_for))
        .route("/authors/{root}/price", put(monthly::set_price))
        .route("/authors/{root}/enough", put(support::enough).delete(support::more))
        .route("/supports/challenge", post(support::challenge)).route("/supports", post(support::claim))
        .route("/supports/{id}", delete(support::hide))
        .route("/projects", get(projects::all).post(projects::make)).route("/projects/cover", post(projects::cover).layer(DefaultBodyLimit::max(9 << 20)))
        .route("/projects/{id}", get(projects::show).put(projects::edit).delete(projects::withdraw)).route("/projects/{id}/open", put(projects::turn))
        .route("/projects/{id}/meant", post(projects::meant)).route("/meant/{key}", put(projects::told).delete(projects::unmeant))
        .route("/companies/{address}", get(company::show)).route("/companies/{address}/acts", post(company::wish)).route("/companies/{address}/owing", get(monthly::owing_to))
        .route("/acts/{id}", get(company::act))
        .route("/me/companies", get(members::mine).put(members::shown)).route("/me/companies/{address}", put(members::join).delete(members::part)).route("/me/companies/{address}/listed", put(members::list))
        .route("/me/wallets", post(members::wallet)).route("/me/wallets/{address}", axum::routing::delete(members::unwallet))
        .route("/badges", get(badges::list).post(badges::make)).route("/badges/picture", post(badges::picture))
        .route("/badges/{id}", put(badges::edit).delete(badges::drop)).route("/badges/{id}/people", get(badges::people).post(badges::give)).route("/badges/{id}/people/{who}", delete(badges::back))
        .route("/me/badges", get(badges::given)).route("/me/badges/{id}", put(badges::answer)).route("/me/wears", put(badges::wear))
        .route("/keys", get(chat::keys).post(chat::set_key))
        .route("/talks", get(chat::list).post(chat::create))
        .route("/talks/public", get(chat::public))
        .route("/talks/{id}", get(chat::one).put(chat::settings).delete(chat::leave))
        .route("/talks/{id}/messages", get(chat::messages).post(chat::send))
        .route("/talks/{id}/messages/{msg}", delete(chat::recall))
        .route("/talks/{id}/read", post(chat::read)).route("/talks/{id}/typing", post(chat::typing))
        .route("/talks/{id}/mine", put(chat::mine))
        .route("/talks/{id}/accept", post(chat::accept))
        .route("/talks/{id}/join", post(chat::join_public))
        .route("/talks/{id}/keys", post(chat::rekey))
        .route("/talks/{id}/members", post(chat::add)).route("/talks/{id}/members/{who}", put(chat::member).delete(chat::kick))
        .route("/talks/{id}/invites", get(chat::invites).post(chat::invite)).route("/talks/{id}/invites/{inv}", delete(chat::revoke)).route("/talks/{id}/renew", post(chat::renew))
        .route("/invites/{inv}", get(chat::peek).post(chat::use_invite))
        .route("/talks/{id}/files", post(chat::put_file).layer(DefaultBodyLimit::max(26 << 20))).route("/files/{file}", get(chat::get_file))
        .route("/reports", post(moderation::report).get(moderation::list)).route("/reports/{id}", post(moderation::act)).route("/reports/pictures/{sha}", get(crate::pictures::proof))
        .route("/subs", get(monthly::mine).post(monthly::begin)).route("/subs/before", get(monthly::before)).route("/subs/owing", get(monthly::owing)).route("/subs/{id}", put(monthly::sent).delete(monthly::stop)).route("/subs/{id}/words", put(monthly::reword))
        .route("/shops/{root}", get(shop::show).put(shop::save))
        .route("/arbiters/{address}", get(arbiters::show))
        .route("/shops/{root}/terms", get(terms::list).post(terms::add)).route("/shops/{root}/terms/{id}", put(terms::change).delete(terms::remove)).route("/shops/{root}/terms/{id}/main", put(terms::choose))
        .route("/shops/{root}/items/{id}", get(shop::item)).route("/shops/{root}/items/{id}/now", get(shop::now_of)).route("/shops/{root}/offers/{number}", get(shop::offer))
        .route("/shop/images", post(shop::image).layer(DefaultBodyLimit::max(9 << 20))).route("/shop/images/{sha}", get(shop::picture))
        .route("/shop/orders", get(shop::orders)).route("/shop/orders/{chain}/{address}", get(shop::order))
        .route("/shop/receipts", post(receipts::hand_in)).route("/shop/buying", post(receipts::buying)).route("/shop/receipts/challenge", post(receipts::challenge)).route("/shop/receipts/fetch", post(receipts::fetch))
        .route("/rehearsal/state", get(crate::rehearsal::state)).route("/rehearsal/platform/{verb}", post(crate::rehearsal::platform))
        .route("/ahead", post(ahead)).route("/sample/{*rest}", post(sample).layer(DefaultBodyLimit::max(24 << 20)))
        .fallback(|| async { err::missing("no such endpoint") });
    Router::new()
        .nest("/api", api)
        .route("/avatars/{sha}", get(crate::pictures::show))
        .route("/cards/{file}", get(card::show))
        .route("/art/{name}", get(drawn))
        .fallback(statics)
        .layer(DefaultBodyLimit::max(6 << 20))
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .layer(middleware::from_fn_with_state(app.clone(), crate::client::apart))
        .with_state(app)
}

async fn config(State(app): S) -> Json<Value> { Json(config_json(&app)) }
fn config_json(app: &App) -> Value {
    let c = &app.cfg;
    json!({"origin": c.origin, "sample": c.sample, "rehearsal": c.rehearsal.is_some(), "companies": c.companies, "now": now(), "zikaron": c.zikaron.as_ref().filter(|z| z.there()).map(|z| &z.origin), "eravon": c.eravon.as_ref().filter(|z| z.there()).map(|z| &z.origin),
        "chains": c.chains.iter().map(|x| json!({"id": x.id, "name": x.name, "nameEn": x.name_en, "rpc": x.browser_rpc, "explorer": x.explorer, "usdc": x.usdc, "confirmations": x.confirmations, "monthly": x.monthly})).collect::<Vec<_>>(),
        "shops": c.shops.iter().map(|x| json!({"id": x.id, "name": x.name, "nameEn": x.name_en, "explorer": x.explorer})).collect::<Vec<_>>(),
        "guild": {"address": c.guild.address, "name": c.guild.name, "nameEn": c.guild.name_en, "site": c.guild.site, "premiumBps": c.guild.premium_bps, "feeBps": c.guild.fee_bps}})
}

/// Sample only: turns the clock forward.
async fn ahead(State(app): S, Json(q): Json<Value>) -> Api<Json<Value>> {
    if !app.cfg.sample { return Err(err::missing("not a sample")) }
    let n = q["seconds"].as_i64().filter(|n| (0..=40 * 86400).contains(n)).ok_or_else(|| err::form("seconds"))?;
    crate::db::AHEAD.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
    // Whoever is signed in stays so.
    app.db.run(|c| c.execute("UPDATE sessions SET expires_at=expires_at+?", [n]))?;
    Ok(Json(json!({"now": now()})))
}

/// The sample's control room, reached through the site so that a page needs only one origin.
async fn sample(State(app): S, Path(rest): Path<String>, body: Bytes) -> Api<Response> {
    let base = app.cfg.control.clone().filter(|_| app.cfg.sample).ok_or_else(|| err::missing("not a sample"))?;
    let res = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(90)).build().map_err(anyhow::Error::from)?.post(format!("{base}/{rest}")).header("content-type", "application/json").body(body).send().await.map_err(|_| err::unread("the control room does not answer"))?;
    let st = StatusCode::from_u16(res.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let b = res.bytes().await.map_err(|_| err::unread("control room"))?;
    Ok((st, [(header::CONTENT_TYPE, "application/json")], b).into_response())
}

/// Covers of the sample's made-up works.
async fn drawn(State(app): S, Path(name): Path<String>) -> Api<Response> {
    let base = app.cfg.control.clone().filter(|_| app.cfg.sample && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))).ok_or_else(|| err::missing("picture"))?;
    let res = reqwest::Client::builder().no_proxy().build().map_err(anyhow::Error::from)?.get(format!("{base}/art/{name}")).send().await.map_err(|_| err::missing("picture"))?;
    Ok(([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "public, max-age=86400")], res.bytes().await.map_err(|_| err::missing("picture"))?).into_response())
}

// ---------- live

#[derive(Deserialize)]
pub struct Topics { topics: Vec<String>, #[serde(default)] ago: u64 }

/// An event stream over POST, so that it can carry the session like every other request.
async fn live(State(app): S, Maybe(me): Maybe, axum::Extension(Visitor(who)): axum::Extension<Visitor>, Json(q): Json<Topics>) -> Api<Response> {
    let mut want: HashSet<String> = q.topics.into_iter().take(100).filter(|t| ["work:", "author:", "talk:", "shop:"].iter().any(|p| t.starts_with(p))).collect();
    if let Some(m) = &me { want.insert(format!("me:{m}")); }
    static OPEN: std::sync::LazyLock<Mutex<HashMap<String, usize>>> = std::sync::LazyLock::new(Mutex::default);
    struct Seat(String);
    impl Drop for Seat { fn drop(&mut self) { if let Ok(mut m) = OPEN.lock() { if let Some(n) = m.get_mut(&self.0) { *n -= 1; if *n == 0 { m.remove(&self.0); } } } } }
    { let mut m = OPEN.lock().unwrap(); let n = m.entry(who.clone()).or_default(); if *n >= 40 { return Err(err::coded(429, "E_RATE")) } *n += 1; }
    let seat = Seat(who);
    let (rx, old) = app.bus.listen(Duration::from_millis(q.ago));
    let tell = |e: &crate::live::Event| format!("id: {}\nevent: {}\ndata: {}\n\n", e.n, e.kind, json!({"topic": e.topic.split(':').next(), "data": e.data}));
    let mut first = format!("event: hello\ndata: {{\"now\":{}}}\n\n", now_ms());
    match old { None => first += "event: again\ndata: {}\n\n", Some(l) => for e in l.iter().filter(|e| want.contains(&e.topic)) { first += &tell(e); } }
    let s = stream::unfold((rx, want, seat, Some(first)), move |(mut rx, want, seat, first)| async move {
        if let Some(f) = first { return Some((Ok::<_, Infallible>(Bytes::from(f)), (rx, want, seat, None))) }
        loop {
            match tokio::time::timeout(Duration::from_secs(20), rx.recv()).await {
                Err(_) => return Some((Ok(Bytes::from_static(b": \n\n")), (rx, want, seat, None))),
                Ok(Ok(e)) => if want.contains(&e.topic) {
                    return Some((Ok(Bytes::from(tell(&e))), (rx, want, seat, None)))
                },
                // Fell behind: say so, and the page reads everything again.
                Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => return Some((Ok(Bytes::from_static(b"event: again\ndata: {}\n\n")), (rx, want, seat, None))),
                Ok(Err(_)) => return None,
            }
        }
    });
    Ok(([(header::CONTENT_TYPE, "text/event-stream"), (header::CACHE_CONTROL, "no-store"), (header::HeaderName::from_static("x-accel-buffering"), "no")], Body::from_stream(s)).into_response())
}

/// Expired sessions and nonces go.
pub async fn sweep(app: Arc<App>) {
    loop {
        let _ = app.db.run(|c| { c.execute("DELETE FROM nonces WHERE expires_at<?", [now()])?; c.execute("DELETE FROM sessions WHERE expires_at<?", [now()])?; c.execute("DELETE FROM old_handles WHERE until<?", [now()])?; c.execute("DELETE FROM notices WHERE at<?", [now() - 90 * 86400]) });
        crate::pictures::sweep(&app);
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
}

// ---------- static files

/// Every page of the site is the same document; the script draws what the address names. For a
/// link preview the document carries the title of the work or the author.
async fn statics(State(app): S, r: Request) -> Response {
    if r.method() != Method::GET && r.method() != Method::HEAD { return StatusCode::METHOD_NOT_ALLOWED.into_response() }
    let p = r.uri().path().trim_start_matches('/').to_string();
    if plain(&p) && p.contains('.') && !p.starts_with('@') {
        let Ok(b) = tokio::fs::read(app.cfg.web.join(&p)).await else { return (StatusCode::NOT_FOUND, "not found").into_response() };
        return file(&r, &p, b);
    }
    let Ok(t) = tokio::fs::read_to_string(app.cfg.web.join("index.html")).await else { return (StatusCode::INTERNAL_SERVER_ERROR, "no index").into_response() };
    let mut tag = String::new();
    for f in ["style.css", "js/main.js"] { if let Ok(b) = tokio::fs::read(app.cfg.web.join(f)).await { tag += &hex_encode(&sha256(&b)[..5]) } }
    // Whoever draws the card for a link sees its address and nothing else, so the address says the language.
    let zh = !r.uri().query().unwrap_or("").split('&').any(|q| q == "lang=en");
    let see = works::preview(&app, &p, zh);
    let image = see.image.unwrap_or_else(|| format!("{}/card-{}.png", app.cfg.origin, if zh { "zh" } else { "en" }));
    let e = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let t = t.replace("{{lang}}", if zh { "zh" } else { "en" }).replace("{{image}}", &e(&image)).replace("{{title}}", &e(&see.title)).replace("{{about}}", &e(&see.about)).replace("{{url}}", &e(&format!("{}/{p}{}", app.cfg.origin, if zh { "" } else { "?lang=en" }))).replace("{{v}}", &tag).replace("{{conf}}", &config_json(&app).to_string().replace('<', "\\u003c"));
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], t).into_response()
}
/// A path that names a file below a folder and leads nowhere else.
pub fn plain(p: &str) -> bool { !p.is_empty() && p.split('/').all(|s| !s.is_empty() && !s.starts_with('.') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))) }
pub fn file(r: &Request, p: &str, b: Vec<u8>) -> Response {
    let etag = format!("\"{}\"", hex_encode(&sha256(&b)[..8]));
    let kind = match p.rsplit('.').next().unwrap_or("") { "js" => "text/javascript; charset=utf-8", "css" => "text/css; charset=utf-8", "svg" => "image/svg+xml", "png" => "image/png", "webp" => "image/webp", "wasm" => "application/wasm", "woff2" => "font/woff2", "ttf" => "font/ttf", "json" => "application/json", "webmanifest" => "application/manifest+json", "ico" => "image/x-icon", _ => "text/plain; charset=utf-8" };
    if r.headers().get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) { return (StatusCode::NOT_MODIFIED, [(header::ETAG, etag)]).into_response() }
    ([(header::CONTENT_TYPE, kind.to_string()), (header::ETAG, etag), (header::CACHE_CONTROL, "no-cache".into())], b).into_response()
}

pub fn b64(b: &[u8]) -> String { base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b) }
pub fn unb64(s: &str) -> Option<Vec<u8>> { base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s).ok() }
