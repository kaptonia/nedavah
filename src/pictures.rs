//! The pictures people put up. Each is written anew, smaller and without what the camera noted
//! beside it, and kept as one file under the digest of its bytes; the books keep its size and who
//! brought it. The original is not kept.
use crate::accounts::decoded;
use crate::db::now;
use crate::error::{self as err, Api};
use crate::web::{Me, S};
use crate::App;
use akhuzan_market::crypto;
use axum::extract::Path;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::extract::State;
use rusqlite::{params, OptionalExtension};
use std::path::PathBuf;

/// What the network in front of the site may keep of a picture, and for how long: one taken down is
/// soon gone there too. It is for that network alone and goes no further.
pub const EDGE: (header::HeaderName, &str) = (header::HeaderName::from_static("cloudflare-cdn-cache-control"), "max-age=120");

/// The longer side of a picture in an article or a set, of one shown by itself elsewhere, and of
/// the copy that lists show.
pub const LARGE: u32 = 2048;
const SMALL: u32 = 720;

fn file(app: &App, sha: &str, small: bool) -> PathBuf { app.cfg.data.join("pictures").join(&sha[..2]).join(if small { format!("{sha}-s") } else { sha.to_string() }) }
fn is_sha(s: &str) -> bool { s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) }
fn put(at: &PathBuf, b: &[u8]) -> std::io::Result<()> {
    if at.exists() { return Ok(()) }
    if let Some(d) = at.parent() { std::fs::create_dir_all(d)? }
    // Whole or not at all.
    let t = at.with_extension(format!("part{}", crypto::hex_encode(&crypto::random::<6>().unwrap_or_default())));
    let mut f = std::fs::File::create(&t)?;
    std::io::Write::write_all(&mut f, b)?;
    f.sync_all()?;
    std::fs::rename(&t, at)
}
/// WebP, with the colour of fine lines kept.
fn encode(img: &image::RgbImage, quality: f32) -> Option<Vec<u8>> {
    let mut c = webp::WebPConfig::new().ok()?;
    c.quality = quality; c.method = 5; c.use_sharp_yuv = 1; c.thread_level = 1;
    webp::Encoder::from_rgb(img, img.width(), img.height()).encode_advanced(&c).ok().map(|m| m.to_vec())
}
fn within(img: image::DynamicImage, side: u32) -> image::DynamicImage { if img.width().max(img.height()) > side { img.resize(side, side, image::imageops::FilterType::Lanczos3) } else { img } }

/// Takes in a picture, no longer on either side than `side`.
pub async fn take(app: &std::sync::Arc<App>, by: &str, body: axum::body::Bytes, side: u32) -> Api<(String, u32, u32)> {
    let a = app.clone();
    let (b, w, h) = tokio::task::spawn_blocking(move || -> Api<_> {
        let mut img = within(decoded(&body)?, side).to_rgba8();
        // What is see-through turns white, not black.
        for p in img.pixels_mut() { let a = p[3] as u32; for i in 0..3 { p[i] = ((p[i] as u32 * a + 255 * (255 - a)) / 255) as u8 } p[3] = 255 }
        let img = image::DynamicImage::ImageRgba8(img).to_rgb8();
        let b = encode(&img, 86.0).ok_or_else(|| err::form("image"))?;
        let (w, h) = (img.width(), img.height());
        // The small copy at once, so that it is there when the page asks.
        if w.max(h) > SMALL { if let Some(s) = encode(&within(image::DynamicImage::ImageRgb8(img), SMALL).to_rgb8(), 78.0) { let _ = put(&file(&a, &crypto::hex_encode(&crypto::sha256(&b)), true), &s); } }
        Ok((b, w, h))
    }).await.map_err(anyhow::Error::from)??;
    Ok((keep(app, by, &b, w, h)?, w, h))
}
/// Keeps bytes that are ready as they are.
pub fn keep(app: &App, by: &str, b: &[u8], w: u32, h: u32) -> Api<String> {
    let sha = crypto::hex_encode(&crypto::sha256(b));
    put(&file(app, &sha, false), b).map_err(anyhow::Error::from)?;
    app.db.run(|c| c.execute("INSERT INTO pictures(sha,w,h,by_account,at,size) VALUES(?,?,?,?,?,?) ON CONFLICT(sha) DO UPDATE SET at=excluded.at, let_go=NULL", params![sha, w, h, by, now(), b.len() as i64]))?;
    Ok(sha)
}
pub fn is(app: &App, sha: &str) -> bool { is_sha(sha) && app.db.run(|c| c.query_row("SELECT 1 FROM pictures WHERE sha=?", [sha], |_| Ok(())).optional()).ok().flatten().is_some() }
pub fn bytes(app: &App, sha: &str) -> Option<Vec<u8>> { if !is_sha(sha) { return None } std::fs::read(file(app, sha, false)).ok() }

/// Everything that wears a picture, whether it can be seen now, and whether the site took it down.
const WORN: &str = "SELECT avatar sha, 1 seen, 0 down FROM accounts WHERE avatar IS NOT NULL
    UNION ALL SELECT cover, hidden IS NULL, coalesce(hidden,'author')<>'author' FROM projects WHERE cover IS NOT NULL
    UNION ALL SELECT p.cover, o.hidden IS NULL, coalesce(o.hidden,'author')<>'author' FROM posts p JOIN works o ON o.id=p.work WHERE p.cover IS NOT NULL
    UNION ALL SELECT pic, hidden IS NULL, hidden IS NOT NULL FROM badges WHERE pic IS NOT NULL
    UNION ALL SELECT json_extract(p.value,'$.sha'), n.hidden IS NULL AND o.hidden IS NULL, n.hidden IS NOT NULL OR o.platform='nedavah' AND coalesce(o.hidden,'author')<>'author' FROM notes n JOIN works o ON o.id=n.work, json_each(n.pics) p";
/// What an open report holds as proof, for whoever decides it.
const PROOF: &str = "SELECT json_extract(p.value,'$.sha') sha FROM reports r, json_each(r.proof,'$.pics') p WHERE r.kind IN ('note','work') AND r.state='open'";

/// `<sha>.jpg` is the picture, `<sha>-s.jpg` the small copy; one that is not there is made when it is asked for.
pub async fn show(State(app): S, Path(name): Path<String>) -> Api<Response> {
    let name = name.split('.').next().unwrap_or("").to_string();
    let (sha, small) = match name.strip_suffix("-s") { Some(s) => (s.to_string(), true), None => (name, false) };
    let none = || err::missing("picture");
    if !is_sha(&sha) { return Err(none()) }
    // A picture goes with what wore it: seen on something, or a draft's that nothing has worn yet.
    // What the site took down is not to be seen wherever else the same picture stands.
    let w: Option<i64> = app.db.run(|c| c.query_row(&format!("SELECT max(w,h) FROM pictures WHERE sha=?1 AND (EXISTS(SELECT 1 FROM ({WORN}) WHERE sha=?1 AND seen) OR let_go IS NULL AND NOT EXISTS(SELECT 1 FROM ({WORN}) WHERE sha=?1)) AND NOT EXISTS(SELECT 1 FROM ({WORN}) WHERE sha=?1 AND down)"), [&sha], |r| r.get(0)).optional())?;
    let w = w.ok_or_else(none)?;
    let small = small && w > i64::from(SMALL);
    let a = app.clone();
    let b = tokio::task::spawn_blocking(move || -> Option<Vec<u8>> {
        let at = file(&a, &sha, small);
        if let Ok(b) = std::fs::read(&at) { return Some(b) }
        if !small { return None }
        let b = encode(&within(decoded(&bytes(&a, &sha)?).ok()?, SMALL).to_rgb8(), 78.0)?;
        let _ = put(&at, &b);
        Some(b)
    }).await.map_err(anyhow::Error::from)?.ok_or_else(none)?;
    let kind = if b.starts_with(b"\x89PNG") { "image/png" } else if b.starts_with(b"RIFF") { "image/webp" } else { "image/jpeg" };
    Ok(([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "public, max-age=86400"), EDGE], b).into_response())
}

/// For whoever decides a report: a picture it holds as proof, also when its author has deleted it.
pub async fn proof(State(app): S, Me(a): Me, Path(sha): Path<String>) -> Api<Response> {
    if !app.cfg.admins.contains(&a) || app.db.run(|c| c.query_row(&format!("SELECT 1 FROM ({PROOF}) WHERE sha=?"), [&sha], |_| Ok(())).optional())?.is_none() { return Err(err::missing("picture")) }
    Ok(([(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "no-store")], bytes(&app, &sha).ok_or_else(|| err::missing("picture"))?).into_response())
}

/// Pictures nothing wears any more are deleted: at once when something let them go, after a week
/// when nothing ever wore them, so that a draft can be finished.
pub fn sweep(app: &App) {
    let gone: Vec<String> = app.db.run(|c| { let mut s = c.prepare(&format!("DELETE FROM pictures WHERE (let_go IS NOT NULL OR at<?) AND sha NOT IN (SELECT sha FROM ({WORN})) AND sha NOT IN ({PROOF}) RETURNING sha"))?; let r = s.query_map([now() - 7 * 86400], |r| r.get(0))?.collect(); r }).unwrap_or_else(|e| { tracing::error!("pictures: {e:#}"); vec![] });
    for s in gone.iter().filter(|s| is_sha(s)) { for small in [false, true] { let _ = std::fs::remove_file(file(app, s, small)); } }
}

/// Pictures used to stand in the books themselves. They are written out, and only when every one
/// of them is there are the books relieved of them.
pub fn move_out(app: &App) -> anyhow::Result<()> {
    if app.db.run(|c| c.query_row("SELECT 1 FROM sqlite_master WHERE type='table' AND name='images'", [], |_| Ok(())).optional())?.is_none() { return Ok(()) }
    let all: Vec<String> = app.db.run(|c| { let mut s = c.prepare("SELECT sha FROM images")?; let r = s.query_map([], |r| r.get(0))?.collect(); r })?;
    for s in &all {
        let b: Vec<u8> = app.db.run(|c| c.query_row("SELECT bytes FROM images WHERE sha=?", [s], |r| r.get(0)))?;
        anyhow::ensure!(is_sha(s) && crypto::hex_encode(&crypto::sha256(&b)) == *s, "picture {s} is not what it was");
        put(&file(app, s, false), &b)?;
    }
    app.db.tx(|c| -> rusqlite::Result<()> { c.execute("INSERT OR IGNORE INTO pictures(sha,w,h,by_account,at,size) SELECT sha,w,h,by_account,at,length(bytes) FROM images", [])?; c.execute_batch("DROP TABLE images") })?;
    app.db.run(|c| c.execute_batch("VACUUM"))?;
    tracing::info!("{} pictures moved out of the books", all.len());
    Ok(())
}
