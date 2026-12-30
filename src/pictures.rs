//! The pictures people put up. Each is written anew, smaller and without what the camera noted
//! beside it, and kept as one file under the digest of its bytes; the books keep its size and who
//! brought it. The original is not kept.
use crate::accounts::decoded;
use crate::db::now;
use crate::error::{self as err, Api};
use crate::web::S;
use crate::App;
use akhuzan_market::crypto;
use axum::extract::Path;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::extract::State;
use rusqlite::{params, OptionalExtension};
use std::path::PathBuf;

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
    app.db.run(|c| c.execute("INSERT INTO pictures VALUES(?,?,?,?,?,?) ON CONFLICT(sha) DO UPDATE SET at=excluded.at", params![sha, w, h, by, now(), b.len() as i64]))?;
    Ok(sha)
}
pub fn is(app: &App, sha: &str) -> bool { is_sha(sha) && app.db.run(|c| c.query_row("SELECT 1 FROM pictures WHERE sha=?", [sha], |_| Ok(())).optional()).ok().flatten().is_some() }
pub fn bytes(app: &App, sha: &str) -> Option<Vec<u8>> { if !is_sha(sha) { return None } std::fs::read(file(app, sha, false)).ok() }

/// `<sha>.jpg` is the picture, `<sha>-s.jpg` the small copy; one that is not there is made when it is asked for.
pub async fn show(State(app): S, Path(name): Path<String>) -> Api<Response> {
    let name = name.split('.').next().unwrap_or("").to_string();
    let (sha, small) = match name.strip_suffix("-s") { Some(s) => (s.to_string(), true), None => (name, false) };
    let none = || err::missing("picture");
    if !is_sha(&sha) { return Err(none()) }
    // A picture goes with the text that was taken down.
    let w: Option<i64> = app.db.run(|c| c.query_row("SELECT max(w,h) FROM pictures WHERE sha=?1 AND NOT EXISTS(SELECT 1 FROM notes n JOIN works o ON o.id=n.work, json_each(n.pics) p WHERE (n.hidden IS NOT NULL OR o.platform='nedavah' AND o.hidden IS NOT NULL) AND json_extract(p.value,'$.sha')=?1) AND NOT EXISTS(SELECT 1 FROM posts p JOIN works o ON o.id=p.work WHERE p.cover=?1 AND o.hidden IS NOT NULL)", [&sha], |r| r.get(0)).optional())?;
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
    Ok(([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "public, max-age=86400")], b).into_response())
}

/// Pictures nothing shows any more are deleted; a week is left for a draft to be finished.
pub fn sweep(app: &App) {
    let gone: Vec<String> = app.db.run(|c| { let mut s = c.prepare("DELETE FROM pictures WHERE at<? AND sha NOT IN (SELECT avatar FROM accounts WHERE avatar IS NOT NULL UNION SELECT cover FROM projects WHERE cover IS NOT NULL UNION SELECT cover FROM posts WHERE cover IS NOT NULL UNION SELECT pic FROM badges WHERE pic IS NOT NULL UNION SELECT json_extract(p.value,'$.sha') FROM notes n, json_each(n.pics) p UNION SELECT json_extract(p.value,'$.sha') FROM reports r, json_each(r.proof,'$.pics') p WHERE r.kind IN ('note','work') AND r.state='open') RETURNING sha")?; let r = s.query_map([now() - 7 * 86400], |r| r.get(0))?.collect(); r }).unwrap_or_default();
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
    app.db.tx(|c| -> rusqlite::Result<()> { c.execute("INSERT OR IGNORE INTO pictures SELECT sha,w,h,by_account,at,length(bytes) FROM images", [])?; c.execute_batch("DROP TABLE images") })?;
    app.db.run(|c| c.execute_batch("VACUUM"))?;
    tracing::info!("{} pictures moved out of the books", all.len());
    Ok(())
}
