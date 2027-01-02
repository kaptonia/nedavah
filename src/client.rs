//! The hosts of the web clients, Zikaron's and Eravon's. Whatever is asked of them is answered here,
//! before the site's own routes: no endpoint of the site can be reached through them.
use crate::web::S;
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

pub async fn apart(State(app): S, r: Request, next: Next) -> Response {
    let host = r.headers().get(header::HOST).and_then(|h| h.to_str().ok()).or_else(|| r.uri().authority().map(|a| a.as_str())).unwrap_or("");
    let Some((z, instead)) = [(&app.cfg.zikaron, "become"), (&app.cfg.eravon, "orders")].into_iter().find_map(|(z, p)| z.as_ref().filter(|z| host.eq_ignore_ascii_case(z.host())).map(|z| (z, p))) else { return next.run(r).await };
    let mut res = if r.method() != Method::GET && r.method() != Method::HEAD { StatusCode::METHOD_NOT_ALLOWED.into_response() }
        else if !z.there() { (StatusCode::FOUND, [(header::LOCATION, format!("{}/{instead}", app.cfg.origin)), (header::CACHE_CONTROL, "no-store".into())]).into_response() }
        else {
            let p = match r.uri().path().trim_start_matches('/') { "" => "index.html", p => p }.to_string();
            match crate::web::plain(&p) { true => tokio::fs::read(z.files.join(&p)).await.ok(), false => None }.map_or_else(|| (StatusCode::NOT_FOUND, "not found").into_response(), |b| { let mut x = crate::web::file(&r, &p, b); if p.ends_with(".html") { x.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")); } x })
        };
    let h = res.headers_mut();
    let mut set = |k: &'static str, v: &str| { if let Ok(v) = HeaderValue::from_str(v) { h.insert(k, v); } };
    set("content-security-policy", &format!("default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; manifest-src 'self'; connect-src 'self' {}; base-uri 'none'; form-action 'none'; frame-ancestors 'none'", z.reads.join(" ")));
    set("x-content-type-options", "nosniff");
    set("referrer-policy", "no-referrer");
    set("permissions-policy", "camera=(), microphone=(), geolocation=(), payment=(), usb=()");
    set("cross-origin-opener-policy", "same-origin");
    set("cross-origin-resource-policy", "same-origin");
    if z.origin.starts_with("https:") { set("strict-transport-security", "max-age=31536000; includeSubDomains") }
    set("x-robots-tag", "noindex, nofollow");
    // Anyone may check these files against the published checksum: nothing on the way may touch them.
    // The program is large and may be compressed on the way; what comes out is the same bytes.
    if h.get(header::CONTENT_TYPE).is_none_or(|v| v != "application/wasm") && h.get(header::CACHE_CONTROL).is_some_and(|v| v == "no-cache") { h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache, no-transform")); }
    res
}
