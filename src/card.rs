//! The picture a link to somebody's page carries where it is posted: their name, handle and face,
//! and a row of blocks worked out from who they are, so that no two people have the same.
use crate::db::now;
use crate::error::{self as err, Api};
use crate::web::{limit, Visitor, S};
use crate::{accounts, bindings, identity, works, App};
use ab_glyph::{Font, FontRef, GlyphId, OutlineCurve, VariableFont};
use akhuzan_market::crypto::{hex_encode, sha256};
use axum::extract::{Extension, Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use unicode_normalization::UnicodeNormalization;

const W: usize = 1200;
const H: usize = 630;
type Rgb = [f32; 3];
const fn rgb(c: u32) -> Rgb { [(c >> 16) as f32, (c >> 8 & 255) as f32, (c & 255) as f32] }
const INK: Rgb = rgb(0x2b2621);
const INK2: Rgb = rgb(0x665e55);
const INK3: Rgb = rgb(0x786f64);
const LINK: Rgb = rgb(0x7f551c);
const EDGE: Rgb = rgb(0xc99a4e);
const BROWN: Rgb = rgb(0x6b4413);
const BLOCKS: [Rgb; 6] = [rgb(0xfcf5e8), rgb(0xf8e6c6), rgb(0xefd3a0), rgb(0xdcae66), rgb(0xb98343), BROWN];
/// The grounds of faces without a picture, as in style.css (`.h0` to `.h5`).
const GROUNDS: [Rgb; 6] = [rgb(0xf3dcb4), rgb(0xecd6c4), rgb(0xe3dfc4), rgb(0xe9d3b8), rgb(0xdfd8cf), rgb(0xf0dfca)];

// ---------- a sheet and what is drawn on it

type P = (f32, f32);
struct Sheet(Vec<Rgb>);
impl Sheet {
    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 || a <= 0.0 { return }
        let p = &mut self.0[y as usize * W + x as usize];
        let a = a.min(1.0);
        for i in 0..3 { p[i] += (c[i] - p[i]) * a }
    }
    /// Fills closed outlines given as straight pieces.
    fn fill(&mut self, lines: &[(P, P)], c: Rgb) {
        if lines.is_empty() { return }
        let all = || lines.iter().flat_map(|l| [l.0, l.1]);
        let (x0, y0) = all().fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
        let (x1, y1) = all().fold((f32::MIN, f32::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
        let (x0, y0) = (x0.floor(), y0.floor());
        let (w, h) = ((x1 - x0).ceil() as usize + 1, (y1 - y0).ceil() as usize + 1);
        if w > 2 * W || h > 2 * H { return }
        let mut r = ab_glyph_rasterizer::Rasterizer::new(w, h);
        for (a, b) in lines { r.draw_line(ab_glyph_rasterizer::point(a.0 - x0, a.1 - y0), ab_glyph_rasterizer::point(b.0 - x0, b.1 - y0)) }
        r.for_each_pixel_2d(|x, y, a| self.blend(x0 as i32 + x as i32, y0 as i32 + y as i32, c, a));
    }
    /// Draws along lines with a round pen.
    fn stroke(&mut self, lines: &[(P, P)], width: f32, c: Rgb) {
        let pad = width / 2.0 + 1.5;
        let all = || lines.iter().flat_map(|l| [l.0, l.1]);
        let (x0, y0) = all().fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
        let (x1, y1) = all().fold((f32::MIN, f32::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
        for y in (y0 - pad) as i32..=(y1 + pad) as i32 {
            for x in (x0 - pad) as i32..=(x1 + pad) as i32 {
                let p = (x as f32 + 0.5, y as f32 + 0.5);
                let d = lines.iter().map(|(a, b)| {
                    let (vx, vy, wx, wy) = (b.0 - a.0, b.1 - a.1, p.0 - a.0, p.1 - a.1);
                    let t = ((vx * wx + vy * wy) / (vx * vx + vy * vy).max(1e-6)).clamp(0.0, 1.0);
                    (wx - t * vx).hypot(wy - t * vy)
                }).fold(f32::MAX, f32::min);
                self.blend(x, y, c, (width / 2.0 - d + 0.5).clamp(0.0, 1.0));
            }
        }
    }
    fn disc(&mut self, cx: f32, cy: f32, r: f32, of: impl Fn(i32, i32) -> Rgb) {
        for y in (cy - r) as i32 - 1..=(cy + r) as i32 + 1 {
            for x in (cx - r) as i32 - 1..=(cx + r) as i32 + 1 {
                let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                self.blend(x, y, of(x, y), (r - d + 0.5).clamp(0.0, 1.0));
            }
        }
    }
}

/// An outline in the making. Curves become short straight pieces.
#[derive(Default)]
struct Pen { at: P, from: P, out: Vec<(P, P)> }
impl Pen {
    fn to(&mut self, p: P) { self.out.push((self.at, p)); self.at = p }
    fn close(&mut self) { if self.at != self.from { self.to(self.from) } }
    fn start(&mut self, p: P) { self.at = p; self.from = p }
    fn quad(&mut self, c: P, p: P) { let a = self.at; for i in 1..=12 { let t = i as f32 / 12.0; let u = 1.0 - t; self.to((u * u * a.0 + 2.0 * u * t * c.0 + t * t * p.0, u * u * a.1 + 2.0 * u * t * c.1 + t * t * p.1)) } }
    /// A quarter of a circle or less, or more: from where the pen stands, around `c`, by `turn` radians.
    fn arc(&mut self, c: P, turn: f32) { let (dx, dy) = (self.at.0 - c.0, self.at.1 - c.1); let n = (turn.abs() * 24.0).ceil() as i32; for i in 1..=n { let a = turn * i as f32 / n as f32; self.to((c.0 + dx * a.cos() - dy * a.sin(), c.1 + dx * a.sin() + dy * a.cos())) } }
}
/// The paths this site draws with: M, L, Q and Z, and their relative kind.
fn path(d: &str) -> Vec<(P, P)> {
    let (mut pen, mut nums, mut cmd) = (Pen::default(), Vec::<f32>::new(), b'M');
    let b = d.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            c if c.is_ascii_alphabetic() => { cmd = c; nums.clear(); if c.eq_ignore_ascii_case(&b'z') { pen.close() } i += 1; }
            b' ' | b',' => i += 1,
            _ => {
                let s = i;
                let mut dot = false;
                i += 1;
                if b[s] == b'.' { dot = true }
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' && !dot) { dot |= b[i] == b'.'; i += 1 }
                let Ok(n) = d[s..i].parse::<f32>() else { return pen.out };
                nums.push(n);
                let rel = |p: P, pen: &Pen| if cmd.is_ascii_lowercase() { (p.0 + pen.at.0, p.1 + pen.at.1) } else { p };
                match (cmd.to_ascii_uppercase(), nums.len()) {
                    (b'M', 2) => { let p = rel((nums[0], nums[1]), &pen); pen.start(p); nums.clear(); cmd = if cmd == b'M' { b'L' } else { b'l' }; }
                    (b'L', 2) => { let p = rel((nums[0], nums[1]), &pen); pen.to(p); nums.clear(); }
                    (b'Q', 4) => { let (c, p) = (rel((nums[0], nums[1]), &pen), rel((nums[2], nums[3]), &pen)); pen.quad(c, p); nums.clear(); }
                    _ => {}
                }
            }
        }
    }
    pen.out
}
fn placed(l: &[(P, P)], k: f32, x: f32, y: f32) -> Vec<(P, P)> { let f = |p: P| (p.0 * k + x, p.1 * k + y); l.iter().map(|l| (f(l.0), f(l.1))).collect() }
fn mark() -> &'static (Vec<(P, P)>, f32) {
    static M: OnceLock<(Vec<(P, P)>, f32)> = OnceLock::new();
    M.get_or_init(|| {
        let t = include_str!("../web/js/mark.js");
        let h = t.split("viewBox=\"").nth(1).and_then(|v| v.split('"').next()).and_then(|v| v.split(' ').nth(3)).and_then(|h| h.parse().ok()).unwrap_or(81.0);
        (t.split(" d=\"").skip(1).filter_map(|d| d.split('"').next()).flat_map(path).collect(), h)
    })
}
const SEAL: &str = "M12 3l2.300 1.700 2.900-.1.800 2.700 2.300 1.700-1 2.700 1 2.700-2.300 1.700-.8 2.700-2.900-.1L12 21l-2.300-1.700-2.900.1-.8-2.700-2.300-1.700 1-2.700-1-2.700L6 7.300l.8-2.700 2.900.1zM8.700 12.200l2.300 2.300 4.300-4.600";

/// Everyone's own row of blocks, from left to right along the foot of the sheet.
fn blocks(s: &mut Sheet, key: &str) {
    let h = sha256(format!("nedavah.card/1\n{key}").as_bytes());
    let u = 84.0f32;
    for i in 0..6 {
        let (a, b, x, y) = (usize::from(h[2 * i]), usize::from(h[2 * i + 1]), W as f32 - (6 - i) as f32 * u, H as f32 - u);
        let bare = i == 0;
        let (kind, turn, f) = (if bare { [1, 2, 3][a % 3] } else { a % 6 }, if bare { 0 } else { (b >> 2) % 4 }, 1 + b % 5);
        if !bare {
            let mut g = (f + 2 + (a >> 4) % 3) % 6;
            if g == f { g = (f + 3) % 6 }
            if g == 5 { g = 0 }
            s.fill(&[((x, y), (x + u, y)), ((x + u, y), (x + u, y + u)), ((x + u, y + u), (x, y + u)), ((x, y + u), (x, y))], BLOCKS[g]);
        }
        let (mut p, q, r) = (Pen::default(), std::f32::consts::FRAC_PI_2, u / 2.0);
        match kind {
            0 => { p.start((0.0, 0.0)); p.to((u, 0.0)); p.arc((0.0, 0.0), q); }
            1 => { p.start((0.0, u)); p.to((0.0, r)); p.arc((r, r), 2.0 * q); p.to((u, u)); }
            2 => { p.start((0.0, u)); p.arc((r, u), 2.0 * q); }
            3 => { p.start((0.0, r)); p.arc((r, r), 4.0 * q); }
            4 => { p.start((0.0, u)); p.to((u, 0.0)); p.to((u, u)); }
            _ => { p.start((0.0, 0.0)); p.arc((0.0, u), q); p.arc((u, 0.0), q); }
        }
        p.close();
        let t = |p: P| { let (mut a, mut b) = (p.0 - r, p.1 - r); for _ in 0..turn { (a, b) = (-b, a) } (a + r + x, b + r + y) };
        s.fill(&p.out.iter().map(|l| (t(l.0), t(l.1))).collect::<Vec<_>>(), BLOCKS[f]);
    }
}

// ---------- letters

struct Face { latin: FontRef<'static>, han: FontRef<'static> }
fn faces() -> &'static [Face; 3] {
    static F: OnceLock<[Face; 3]> = OnceLock::new();
    F.get_or_init(|| {
        let f = |latin: &'static [u8], weight: f32| {
            let mut han = FontRef::try_from_slice(include_bytes!("fonts/NotoSansSC-wght.ttf")).expect("the font in this repository");
            han.set_variation(b"wght", weight);
            Face { latin: FontRef::try_from_slice(latin).expect("the font in this repository"), han }
        };
        [f(include_bytes!("fonts/Inter-Regular.ttf"), 400.0), f(include_bytes!("fonts/Inter-Medium.ttf"), 500.0), f(include_bytes!("fonts/Inter-SemiBold.ttf"), 600.0)]
    })
}
impl Face {
    fn of(&self, c: char) -> Option<(&FontRef<'static>, GlyphId)> { [&self.latin, &self.han].into_iter().map(|f| (f, f.glyph_id(c))).find(|(_, g)| g.0 != 0) }
    fn wide(&self, c: char, size: f32) -> f32 { self.of(c).map_or(0.0, |(f, g)| f.h_advance_unscaled(g) * size / f.units_per_em().unwrap_or(1000.0)) }
    fn width(&self, t: &str, size: f32, gap: f32) -> f32 { t.chars().map(|c| self.wide(c, size) + gap).sum() }
}
/// What of a text these fonts can write. Signs they lack, emoji among them, are left out; a letter
/// they lack means the text is in a script they do not have, and then there is none of it.
fn writable(t: &str) -> Option<String> {
    let f = &faces()[0];
    let mut out = String::new();
    for c in t.nfc() {
        if c.is_whitespace() { out.push(' ') } else if f.of(c).is_some() { out.push(c) } else if c.is_alphanumeric() { return None }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    (!out.is_empty()).then_some(out)
}
fn write(s: &mut Sheet, f: &Face, t: &str, size: f32, gap: f32, mut x: f32, y: f32, c: Rgb) -> f32 {
    for ch in t.chars() {
        if let Some((font, g)) = f.of(ch) {
            let k = size / font.units_per_em().unwrap_or(1000.0);
            if let Some(o) = font.outline(g) {
                let p = |p: ab_glyph::Point| (x + p.x * k, y - p.y * k);
                let mut lines = Vec::new();
                for v in &o.curves {
                    match v {
                        OutlineCurve::Line(a, b) => lines.push((p(*a), p(*b))),
                        OutlineCurve::Quad(a, b, d) => { let mut n = Pen::default(); n.start(p(*a)); n.quad(p(*b), p(*d)); lines.extend(n.out) }
                        OutlineCurve::Cubic(a, b, d, e) => { let (a, b, d, e) = (p(*a), p(*b), p(*d), p(*e)); let mut n = Pen::default(); n.start(a); for i in 1..=14 { let t = i as f32 / 14.0; let u = 1.0 - t; let f = |a: f32, b: f32, d: f32, e: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * d + t * t * t * e; n.to((f(a.0, b.0, d.0, e.0), f(a.1, b.1, d.1, e.1))) } lines.extend(n.out) }
                    }
                }
                s.fill(&lines, c);
            }
        }
        x += f.wide(ch, size) + gap;
    }
    x
}
fn short(f: &Face, t: &str, size: f32, gap: f32, most: f32) -> String {
    if f.width(t, size, gap) <= most { return t.into() }
    let mut o: Vec<char> = t.chars().collect();
    while o.len() > 1 && f.width(&o.iter().collect::<String>(), size, gap) + f.wide('…', size) > most { o.pop(); }
    o.iter().collect::<String>().trim_end().to_string() + "…"
}
/// Two lines at most. A word stays whole, Chinese breaks anywhere but before a closing mark.
fn wrapped(f: &Face, t: &str, size: f32, most: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut word = String::new();
    let han = |c: char| ('\u{2e80}'..='\u{9fff}').contains(&c) || ('\u{ac00}'..='\u{d7ff}').contains(&c) || ('\u{f900}'..='\u{ffef}').contains(&c);
    let closing = |c: char| "，。、！？；：）」』》】…·,.!?;:)".contains(c);
    let put = |w: &str, lines: &mut Vec<String>| {
        let last = lines.last_mut().expect("a line");
        if !last.is_empty() && f.width(&(last.clone() + w.trim_end()), size, 0.0) > most { lines.push(w.trim_start().into()) } else { last.push_str(w) }
    };
    for c in t.chars() {
        if closing(c) { word.push(c); continue }
        if han(c) || word.ends_with(' ') || word.chars().last().is_some_and(han) || word.chars().last().is_some_and(closing) { put(&word, &mut lines); word.clear() }
        word.push(c);
    }
    put(&word, &mut lines);
    if lines.len() > 2 { let rest = lines[1..].concat(); lines.truncate(1); lines.push(short(f, &rest, size, 0.0, most)) }
    lines.into_iter().map(|l| short(f, l.trim(), size, 0.0, most)).filter(|l| !l.is_empty()).collect()
}

// ---------- the card

/// All that is on a card; when any of it changes, the card has a new address.
#[derive(Clone, serde::Serialize)]
struct Who { key: String, name: String, handle: Option<String>, bio: Option<String>, verified: bool, on: Vec<String>, face: Option<String> }
fn platform(p: &str, handle: &str) -> String { match p { "youtube" => "YouTube", "x" => "X", "github" => "GitHub", "bilibili" => "Bilibili", "substack" => "Substack", "soundcloud" => "SoundCloud", "pixiv" => "Pixiv", _ => handle }.into() }
/// `a-0x…` is a creator by their identity, `u-0x…` an account.
fn who(app: &App, id: &str) -> Option<Who> {
    let text = |v: &Value| v.as_str().map(str::to_string).filter(|s| !s.is_empty());
    let key = id.get(2..)?.to_string();
    if !identity::is_root(&key) { return None }
    if id.starts_with("a-") {
        if !bindings::joined(app, &key) { return None }
        let a = works::author_json(app, &key);
        let on = a["accounts"].as_array()?.iter().filter(|x| x["state"] == "ok").map(|x| platform(x["platform"].as_str().unwrap_or(""), x["handle"].as_str().unwrap_or(""))).collect::<std::collections::BTreeSet<_>>();
        return Some(Who { name: text(&a["name"]).unwrap_or_default(), handle: text(&a["here"][0]["handle"]), bio: text(&a["bio"]), verified: true, on: on.into_iter().take(4).collect(), face: text(&a["avatar"]), key });
    }
    let c = accounts::card(app, &key);
    if !id.starts_with("u-") || c["handle"].is_null() || c["off"] == true { return None }
    Some(Who { name: text(&c["name"]).unwrap_or_default(), handle: text(&c["handle"]), bio: works::bio(app, &key), verified: false, on: vec![], face: text(&c["avatar"]).map(|a| format!("/avatars/{a}.jpg")), key })
}
fn tag(w: &Who) -> String { hex_encode(&sha256(format!("1{}", json!(w)).as_bytes())[..5]) }
pub fn address(app: &App, id: &str) -> Option<String> { who(app, id).map(|w| format!("{}/cards/{id}.png?v={}", app.cfg.origin, tag(&w))) }

fn draw(w: &Who, face: Option<image::RgbImage>) -> anyhow::Result<Vec<u8>> {
    let mut s = Sheet(vec![[255.0; 3]; W * H]);
    let [thin, mid, thick] = faces();
    blocks(&mut s, &w.key);
    let (m, h) = mark();
    s.fill(&placed(m, 44.0 / h, 84.0, 502.0), BROWN);
    // The name: smaller when long, cut when longer still. A name in a script these fonts lack gives way to the handle.
    let handle = w.handle.as_ref().map(|h| format!("@{h}"));
    let (name, under) = match writable(&w.name) { Some(n) => (n, handle), None => (handle.unwrap_or_else(|| format!("{}…{}", &w.key[..6], &w.key[38..])), None) };
    let room = if w.verified { 574.0 } else { 640.0 };
    let mut size = 76.0;
    while size > 48.0 && thick.width(&name, size, -0.02 * size) > room { size -= 2.0 }
    let name = short(thick, &name, size, -0.02 * size, room);
    let x = write(&mut s, thick, &name, size, -0.02 * size, 84.0, 164.0, INK);
    if w.verified { let k = 50.0 / 24.0; s.stroke(&placed(&path(SEAL), k, x + 14.0, 164.0 - size * 0.36 - 25.0), 1.9 * k, EDGE) }
    let mut y = 164.0;
    if let Some(h) = under { y += 58.0; write(&mut s, mid, &short(mid, &h, 36.0, 0.0, 640.0), 36.0, 0.0, 84.0, y, LINK); }
    if let Some(b) = w.bio.as_deref().and_then(writable) { y += 26.0; for l in wrapped(thin, &b, 30.0, 640.0) { y += 47.0; write(&mut s, thin, &l, 30.0, 0.0, 84.0, y, INK2); } y += 18.0 } else { y += 16.0 }
    let mut x = 84.0;
    for (i, p) in w.on.iter().filter_map(|p| writable(p)).enumerate() {
        if x + 40.0 + thin.width(&p, 26.0, 0.0) > 740.0 { break }
        if i > 0 { s.disc(x + 18.0, y + 38.0, 2.6, |_, _| EDGE); x += 36.0 }
        x = write(&mut s, thin, &p, 26.0, 0.0, x, y + 48.0, INK3);
    }
    let (cx, cy, r) = (966.0, 234.0, 150.0);
    match face {
        Some(i) => { s.disc(cx, cy, r + 2.0, |_, _| rgb(0xe2dcd3)); s.disc(cx, cy, r, |x, y| { let p = i.get_pixel((x - 816).clamp(0, 299) as u32, (y - 84).clamp(0, 299) as u32); [p[0].into(), p[1].into(), p[2].into()] }) }
        None => {
            // The same ground the pages give this account (util.js, avatar).
            let g = w.key.encode_utf16().fold(7u32, |a, c| a.wrapping_mul(31).wrapping_add(c.into())) % 6;
            s.disc(cx, cy, r, |_, _| GROUNDS[g as usize]);
            let l = name.trim_start_matches('@').chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            write(&mut s, thick, &l, 132.0, 0.0, cx - thick.width(&l, 132.0, 0.0) / 2.0, cy + 48.0, rgb(0x5b3d14));
        }
    }
    let mut img = image::RgbImage::new(W as u32, H as u32);
    for (p, c) in img.pixels_mut().zip(&s.0) { *p = image::Rgb(c.map(|v| v.round().clamp(0.0, 255.0) as u8)) }
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}
/// A face as the pages show it: one kept here, or the platform's own.
async fn face(app: &App, at: &str) -> Option<image::RgbImage> {
    let b = if let Some(f) = at.strip_prefix("/avatars/") { let sha = f.split('.').next()?.to_string(); app.db.run(|c| c.query_row("SELECT bytes FROM images WHERE sha=?", [sha], |r| r.get::<_, Vec<u8>>(0))).ok()? } else { app.resolver.net.picture(&url::Url::parse(at).ok()?, 4 << 20).await.ok()? };
    tokio::task::spawn_blocking(move || {
        let mut r = image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?;
        let mut l = image::Limits::default(); l.max_image_width = Some(4096); l.max_image_height = Some(4096); r.limits(l);
        Some(r.decode().ok()?.resize_to_fill(300, 300, image::imageops::FilterType::Lanczos3).to_rgb8())
    }).await.ok()?
}
type Kept = Mutex<HashMap<String, (String, i64, Arc<Vec<u8>>)>>;
pub async fn show(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Path(file): Path<String>) -> Api<Response> {
    static KEPT: OnceLock<Kept> = OnceLock::new();
    let kept = KEPT.get_or_init(Default::default);
    let id = file.strip_suffix(".png").ok_or_else(|| err::missing("card"))?.to_lowercase();
    let w = who(&app, &id).ok_or_else(|| err::missing("card"))?;
    let t = tag(&w);
    let had = kept.lock().ok().and_then(|m| m.get(&id).filter(|k| k.0 == t && now() - k.1 < 86400).map(|k| k.2.clone()));
    let b = match had {
        Some(b) => b,
        None => {
            limit(&app, &ip, "card", 30)?;
            let f = match &w.face { Some(a) => face(&app, a).await, None => None };
            let b = Arc::new(tokio::task::spawn_blocking(move || draw(&w, f)).await.map_err(anyhow::Error::from)??);
            if let Ok(mut m) = kept.lock() { if m.len() >= 100 { m.clear() } m.insert(id, (t, now(), b.clone())); }
            b
        }
    };
    Ok(([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "public, max-age=86400")], b.as_ref().clone()).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn texts_these_fonts_can_write() {
        assert_eq!(writable("林夏 🌿 Film").as_deref(), Some("林夏 Film"));
        assert_eq!(writable("עדה"), None);
        assert_eq!(writable("🌿🌿"), None);
        let f = &faces()[0];
        let l = wrapped(f, "讲近代中国的普通人。欢迎把家里的老照片、老物件发给我看。讲近代中国的普通人。欢迎把家里的老照片、老物件发给我看。", 30.0, 640.0);
        assert!(l.len() == 2 && l[1].ends_with('…') && l.iter().all(|l| f.width(l, 30.0, 0.0) <= 640.0), "{l:?}");
        assert!(!l[1].starts_with(['，', '。', '、']));
    }
    #[test]
    fn a_card_of_anybody_can_be_drawn() {
        for (name, bio) in [("A".repeat(200), "x".repeat(400)), (String::new(), String::new()), ("עדה".into(), "🌿".into())] {
            let w = Who { key: format!("0x{}", "ab".repeat(20)), name, handle: None, bio: Some(bio), verified: true, on: vec!["a.very.long.site.example.org".into(); 4], face: None };
            assert!(draw(&w, None).unwrap().starts_with(b"\x89PNG"));
        }
    }
}
