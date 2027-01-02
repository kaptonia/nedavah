//! The picture a link carries where it is posted. Somebody's page: their name, handle and face. A
//! work or a project: its title, whose it is, and its cover when it has one. Each has a row of
//! blocks worked out from what it is, so that no two are the same.
use crate::db::now;
use crate::error::{self as err, Api};
use crate::web::{limit, Visitor, S};
use crate::{accounts, bindings, company, grants, identity, projects, works, App};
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

/// Everyone's own row of blocks, from left to right along the foot of the sheet. Under a cover the
/// row is as wide as the cover, and the first one is a full tile like the rest.
fn blocks(s: &mut Sheet, key: &str, u: f32, full: bool) {
    let h = sha256(format!("nedavah.card/1\n{key}").as_bytes());
    for i in 0..6 {
        let (a, b, x, y) = (usize::from(h[2 * i]), usize::from(h[2 * i + 1]), W as f32 - (6 - i) as f32 * u, H as f32 - u);
        let bare = i == 0 && !full;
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
/// So many lines at most. A word stays whole unless it is wider than a line, Chinese breaks
/// anywhere but before a closing mark.
fn wrapped(f: &Face, t: &str, size: f32, most: f32, rows: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut word = String::new();
    let han = |c: char| ('\u{2e80}'..='\u{9fff}').contains(&c) || ('\u{ac00}'..='\u{d7ff}').contains(&c) || ('\u{f900}'..='\u{ffef}').contains(&c);
    let closing = |c: char| "，。、！？；：）」』》】…·,.!?;:)".contains(c);
    let put = |w: &str, lines: &mut Vec<String>| {
        if f.width(w.trim(), size, 0.0) > most {
            for c in w.chars() { let last = lines.last_mut().expect("a line"); if !last.is_empty() && f.width(&format!("{last}{c}"), size, 0.0) > most { lines.push(c.into()) } else { last.push(c) } }
            return;
        }
        let last = lines.last_mut().expect("a line");
        if !last.is_empty() && f.width(&(last.clone() + w.trim_end()), size, 0.0) > most { lines.push(w.trim_start().into()) } else { last.push_str(w) }
    };
    for c in t.chars() {
        if closing(c) { word.push(c); continue }
        if han(c) || word.ends_with(' ') || word.chars().last().is_some_and(han) || word.chars().last().is_some_and(closing) { put(&word, &mut lines); word.clear() }
        word.push(c);
    }
    put(&word, &mut lines);
    if lines.len() > rows { let rest = lines[rows - 1..].concat(); lines.truncate(rows - 1); lines.push(short(f, &rest, size, 0.0, most)) }
    lines.into_iter().map(|l| short(f, l.trim(), size, 0.0, most)).filter(|l| !l.is_empty()).collect()
}

// ---------- the card

/// All that is on a card; when any of it changes, the card has a new address.
#[derive(Clone, serde::Serialize)]
struct Who { key: String, name: String, handle: Option<String>, bio: Option<String>, verified: bool, on: Vec<String>, face: Option<String> }
fn platform(p: &str, handle: &str) -> String { match p { "youtube" => "YouTube", "x" => "X", "github" => "GitHub", "bilibili" => "Bilibili", "substack" => "Substack", "soundcloud" => "SoundCloud", "pixiv" => "Pixiv", "nedavah" | "here" => "nedavah", _ => handle }.into() }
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

fn sheet(key: &str, u: f32, full: bool) -> Sheet {
    let mut s = Sheet(vec![[255.0; 3]; W * H]);
    blocks(&mut s, key, u, full);
    let (m, h) = mark();
    s.fill(&placed(m, 44.0 / h, 84.0, 502.0), BROWN);
    s
}
fn seal(s: &mut Sheet, size: f32, x: f32, mid: f32) { let k = size / 24.0; s.stroke(&placed(&path(SEAL), k, x, mid - size / 2.0), 1.9 * k, EDGE) }
/// A round face, or the first letter of the name on the ground the pages give this key (util.js, avatar).
fn round(s: &mut Sheet, (cx, cy, r): (f32, f32, f32), face: Option<&image::RgbImage>, key: &str, name: &str) {
    match face {
        Some(i) => {
            let (x0, y0, n) = ((cx - r) as i32, (cy - r) as i32, i.width() as i32 - 1);
            s.disc(cx, cy, r + 2.0, |_, _| rgb(0xe2dcd3));
            s.disc(cx, cy, r, |x, y| { let p = i.get_pixel((x - x0).clamp(0, n) as u32, (y - y0).clamp(0, n) as u32); [p[0].into(), p[1].into(), p[2].into()] })
        }
        None => {
            let g = key.encode_utf16().fold(7u32, |a, c| a.wrapping_mul(31).wrapping_add(c.into())) % 6;
            s.disc(cx, cy, r, |_, _| GROUNDS[g as usize]);
            let (f, l, size) = (&faces()[2], name.trim_start_matches('@').chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(), r * 0.88);
            write(s, f, &l, size, 0.0, cx - f.width(&l, size, 0.0) / 2.0, cy + size * 0.364, rgb(0x5b3d14));
        }
    }
}
/// Small words with a dot between them, as many as fit before `end`.
fn facts(s: &mut Sheet, v: &[String], size: f32, mut x: f32, y: f32, end: f32) {
    let f = &faces()[0];
    for (i, p) in v.iter().filter_map(|p| writable(p)).enumerate() {
        if x + 40.0 + f.width(&p, size, 0.0) > end { break }
        if i > 0 { s.disc(x + 18.0, y - 10.0, 2.6, |_, _| EDGE); x += 36.0 }
        x = write(s, f, &p, size, 0.0, x, y, INK3);
    }
}
fn png(s: &Sheet) -> anyhow::Result<Vec<u8>> {
    let mut img = image::RgbImage::new(W as u32, H as u32);
    for (p, c) in img.pixels_mut().zip(&s.0) { *p = image::Rgb(c.map(|v| v.round().clamp(0.0, 255.0) as u8)) }
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}
fn draw(w: &Who, face: Option<image::RgbImage>) -> anyhow::Result<Vec<u8>> {
    let mut s = sheet(&w.key, 84.0, false);
    let [thin, mid, thick] = faces();
    // The name: smaller when long, cut when longer still. A name in a script these fonts lack gives way to the handle.
    let handle = w.handle.as_ref().map(|h| format!("@{h}"));
    let (name, under) = match writable(&w.name) { Some(n) => (n, handle), None => (handle.unwrap_or_else(|| format!("{}…{}", &w.key[..6], &w.key[38..])), None) };
    let room = if w.verified { 574.0 } else { 640.0 };
    let mut size = 76.0;
    while size > 48.0 && thick.width(&name, size, -0.02 * size) > room { size -= 2.0 }
    let name = short(thick, &name, size, -0.02 * size, room);
    let x = write(&mut s, thick, &name, size, -0.02 * size, 84.0, 164.0, INK);
    if w.verified { seal(&mut s, 50.0, x + 14.0, 164.0 - size * 0.36) }
    let mut y = 164.0;
    if let Some(h) = under { y += 58.0; write(&mut s, mid, &short(mid, &h, 36.0, 0.0, 640.0), 36.0, 0.0, 84.0, y, LINK); }
    if let Some(b) = w.bio.as_deref().and_then(writable) { y += 26.0; for l in wrapped(thin, &b, 30.0, 640.0, 2) { y += 47.0; write(&mut s, thin, &l, 30.0, 0.0, 84.0, y, INK2); } y += 18.0 } else { y += 16.0 }
    facts(&mut s, &w.on, 26.0, 84.0, y + 48.0, 740.0);
    round(&mut s, (966.0, 234.0, 150.0), face.as_ref(), &w.key, &name);
    png(&s)
}

/// A work or a project. `line` stands under the title when there is no cover.
#[derive(Clone, serde::Serialize)]
struct Piece { key: String, title: String, line: Option<String>, by: String, root: String, verified: bool, face: Option<String>, facts: Vec<String>, cover: Option<String> }
/// `w-…-zh` and `w-…-en` are a work, `p-…-zh` and `p-…-en` a project.
fn piece(app: &App, id: &str) -> Option<Piece> {
    let text = |v: &Value| v.as_str().map(str::to_string).filter(|s| !s.is_empty());
    let (id, zh) = if let Some(i) = id.strip_suffix("-zh") { (i, true) } else { (id.strip_suffix("-en")?, false) };
    let whose = |root: &str| { let a = works::author_json(app, root); let handle = text(&a["here"][0]["handle"]).map(|h| format!("@{h}")); (text(&a["name"]).filter(|n| writable(n).is_some()).or(handle).unwrap_or_else(|| format!("{}…{}", &root[..6], &root[38..])), text(&a["avatar"])) };
    if let Some(i) = id.strip_prefix("w-") {
        let w = works::cards(app, &[i.to_string()]).remove(i)?;
        let (root, title) = (text(&w["root"])?, text(&w["title"])?);
        // A repository's title is its name and what it says of itself.
        let (title, about) = match title.split_once(": ") { Some((n, a)) if w["kind"] == "repo" => (n.to_string(), Some(a.to_string())), _ => (title, None) };
        let cover = text(&w["thumb"]).or_else(|| text(&w["picture"]));
        let n = grants::records_brief(app, i)["ok"].as_i64().unwrap_or(0);
        let mut facts = vec![platform(w["platform"].as_str()?, w["handle"].as_str().unwrap_or(""))];
        // Beside a cover there is room for one of the two.
        if cover.is_none() || n == 0 { if let Some(t) = w["published"].as_i64() { /* the picture cannot know whose clock reads it: Chinese cards go by Beijing time, the others by UTC */ facts.push(accounts::iso(t + if zh { 8 * 3600 } else { 0 })[..10].into()) } }
        if n > 0 { facts.push(if zh { format!("{n} 个版本已核验") } else { format!("{n} version{} verified", if n == 1 { "" } else { "s" }) }) }
        let (by, face) = whose(&root);
        writable(&title)?;
        return Some(Piece { key: i.into(), title, line: text(&w["line"]).or(about), by, root, verified: true, face, facts, cover });
    }
    let i = id.strip_prefix("p-")?;
    projects::title(app, i)?;
    let p = projects::brief_of(app, i)?;
    let (root, title, n) = (text(&p["root"])?, text(&p["title"])?, projects::size(app, i));
    let mut facts = vec![if zh { "项目" } else { "Project" }.to_string()];
    if n > 0 { facts.push(if zh { format!("{n} 件作品") } else { format!("{n} work{}", if n == 1 { "" } else { "s" }) }) }
    // A company's project is told as the company's, where companies are shown.
    let firm = text(&p["company"]["address"]).filter(|_| app.cfg.companies).and_then(|a| Some((company::title(app, &a)?, a)));
    let ((by, face), root, verified) = match firm { Some((n, a)) => ((n, None), a, false), None => (whose(&root), root, true) };
    writable(&title)?;
    Some(Piece { key: i.into(), title, line: text(&p["about"]).and_then(|a| a.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_string)), by, root, verified, face, facts, cover: text(&p["cover"]) })
}
fn draw_piece(w: &Piece, face: Option<image::RgbImage>, cover: Option<image::RgbImage>) -> anyhow::Result<Vec<u8>> {
    let [thin, _, thick] = faces();
    let title = writable(&w.title).unwrap_or_default();
    let by = writable(&w.by).unwrap_or_default();
    if let Some(c) = cover {
        // Two halves: the words, and the cover from edge to edge on its row of blocks.
        let mut s = sheet(&w.key, 100.0, true);
        for (x, y, p) in c.enumerate_pixels() { s.0[y as usize * W + 600 + x as usize] = [p[0].into(), p[1].into(), p[2].into()] }
        // A little smaller when that saves a line with a single letter on it.
        let size = [50.0, 48.0, 46.0, 44.0].into_iter().find(|z| wrapped(thick, &title, *z, 456.0, 9).len() <= 2).unwrap_or(50.0);
        for (i, l) in wrapped(thick, &title, size, 456.0, 4).iter().enumerate() { write(&mut s, thick, l, size, -0.5, 84.0, 126.0 + 1.3 * size * i as f32, INK); }
        round(&mut s, (120.0, 394.0, 36.0), face.as_ref(), &w.root, &by);
        let by = short(thick, &by, 30.0, 0.0, if w.verified { 326.0 } else { 366.0 });
        let x = write(&mut s, thick, &by, 30.0, 0.0, 174.0, 387.0, INK);
        if w.verified { seal(&mut s, 30.0, x + 10.0, 377.0) }
        facts(&mut s, &w.facts, 24.0, 174.0, 422.0, 580.0);
        return png(&s);
    }
    let mut s = sheet(&w.key, 84.0, false);
    // One line, as large as it goes; a longer title takes up to three smaller ones.
    let mut size = 72.0;
    while size > 56.0 && thick.width(&title, size, -0.02 * size) > 760.0 { size -= 2.0 }
    let mut y = 154.0;
    if thick.width(&title, size, -0.02 * size) <= 760.0 { write(&mut s, thick, &title, size, -0.02 * size, 84.0, y, INK); } else {
        for (i, l) in wrapped(thick, &title, 50.0, 760.0, 3).iter().enumerate() { y = 128.0 + 64.0 * i as f32; write(&mut s, thick, l, 50.0, -0.5, 84.0, y, INK); }
    }
    if let Some(l) = w.line.as_deref().and_then(writable) { y += 26.0; for l in wrapped(thin, &l, 30.0, 760.0, 2) { y += 45.0; write(&mut s, thin, &l, 30.0, 0.0, 84.0, y, INK2); } }
    round(&mut s, (1024.0, 176.0, 92.0), face.as_ref(), &w.root, &by);
    let mut x = write(&mut s, thick, &short(thick, &by, 26.0, 0.0, 420.0), 26.0, 0.0, 84.0, 431.0, INK);
    if w.verified { seal(&mut s, 30.0, x + 12.0, 422.0); x += 42.0 }
    s.disc(x + 18.0, 421.0, 2.6, |_, _| EDGE);
    facts(&mut s, &w.facts, 26.0, x + 36.0, 431.0, 1116.0);
    png(&s)
}

#[derive(Clone, serde::Serialize)]
#[serde(untagged)]
enum Card { Who(Who), Piece(Piece) }
fn card(app: &App, id: &str) -> Option<Card> { if id.starts_with("a-") || id.starts_with("u-") { who(app, id).map(Card::Who) } else { piece(app, id).map(Card::Piece) } }
fn tag(w: &Card) -> String { hex_encode(&sha256(format!("1{}", json!(w)).as_bytes())[..5]) }
pub fn address(app: &App, id: &str) -> Option<String> { card(app, id).map(|w| format!("{}/cards/{id}.png?v={}", app.cfg.origin, tag(&w))) }

/// A picture as the pages show it, one kept here or the platform's own, cut to `w` by `h`.
async fn picture(app: &App, at: &str, w: u32, h: u32) -> Option<image::RgbImage> {
    let mut bars = false;
    let b = if let Some(f) = at.strip_prefix("/avatars/") { crate::pictures::bytes(app, f.split('.').next()?)? } else {
        let get = |u: String| async move { app.resolver.net.picture(&url::Url::parse(&u).ok()?, 8 << 20).await.ok() };
        // YouTube has a large still of many videos; the one every video has stands between black bars.
        let large = if at.starts_with("https://i.ytimg.com/") && at.ends_with("/hqdefault.jpg") { bars = true; get(at.replace("/hqdefault.jpg", "/maxresdefault.jpg")).await } else { None };
        match large { Some(b) => { bars = false; b } None => get(at.to_string()).await? }
    };
    tokio::task::spawn_blocking(move || {
        let mut r = image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?;
        let mut l = image::Limits::default(); l.max_image_width = Some(8192); l.max_image_height = Some(8192); l.max_alloc = Some(200 << 20); r.limits(l);
        let mut i = r.decode().ok()?;
        if bars { let t = i.width() * 9 / 16; if t < i.height() { i = i.crop_imm(0, (i.height() - t) / 2, i.width(), t) } }
        let i = i.resize_to_fill(w, h, image::imageops::FilterType::Lanczos3).to_rgba8();
        // What shows through is the white of the sheet.
        Some(image::RgbImage::from_fn(w, h, |x, y| { let p = i.get_pixel(x, y); let a = u32::from(p[3]); image::Rgb([0, 1, 2].map(|k| ((u32::from(p[k]) * a + 255 * (255 - a)) / 255) as u8)) }))
    }).await.ok()?
}
type Kept = Mutex<HashMap<String, (String, i64, Arc<Vec<u8>>)>>;
pub async fn show(State(app): S, Extension(Visitor(ip)): Extension<Visitor>, Path(file): Path<String>) -> Api<Response> {
    static KEPT: OnceLock<Kept> = OnceLock::new();
    let kept = KEPT.get_or_init(Default::default);
    let id = file.strip_suffix(".png").ok_or_else(|| err::missing("card"))?.to_lowercase();
    let w = card(&app, &id).ok_or_else(|| err::missing("card"))?;
    let t = tag(&w);
    let had = kept.lock().ok().and_then(|m| m.get(&id).filter(|k| k.0 == t && now() - k.1 < 86400).map(|k| k.2.clone()));
    let (b, whole) = match had {
        Some(b) => (b, true),
        None => {
            limit(&app, &ip, "card", 30)?;
            let get = |at: Option<String>, w: u32, h: u32| { let app = app.clone(); async move { match at { Some(a) => { let p = picture(&app, &a, w, h).await; (p.is_some(), p) } None => (true, None) } } };
            let (whole, b) = match w {
                Card::Who(w) => { let (ok, f) = get(w.face.clone(), 300, 300).await; (ok, tokio::task::spawn_blocking(move || draw(&w, f)).await.map_err(anyhow::Error::from)??) }
                Card::Piece(w) => {
                    let (c_ok, c) = get(w.cover.clone(), 600, 530).await;
                    let n = if c.is_some() { 72 } else { 184 };
                    let (f_ok, f) = get(w.face.clone(), n, n).await;
                    (c_ok && f_ok, tokio::task::spawn_blocking(move || draw_piece(&w, f, c)).await.map_err(anyhow::Error::from)??)
                }
            };
            let b = Arc::new(b);
            // One drawn without a picture it should have had is not kept.
            if whole { if let Ok(mut m) = kept.lock() { if m.len() >= 100 { m.clear() } m.insert(id, (t, now(), b.clone())); } }
            (b, whole)
        }
    };
    Ok(([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, if whole { "public, max-age=86400" } else { "public, max-age=60" }), crate::pictures::EDGE], b.as_ref().clone()).into_response())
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
        let l = wrapped(f, "讲近代中国的普通人。欢迎把家里的老照片、老物件发给我看。讲近代中国的普通人。欢迎把家里的老照片、老物件发给我看。", 30.0, 640.0, 2);
        assert!(l.len() == 2 && l[1].ends_with('…') && l.iter().all(|l| f.width(l, 30.0, 0.0) <= 640.0), "{l:?}");
        assert!(!l[1].starts_with(['，', '。', '、']));
    }
    #[test]
    fn a_card_of_anything_can_be_drawn() {
        for title in ["a/".to_string() + &"b".repeat(200), "一九三七年的雨季".repeat(20), "kaptonia/zikaron".into(), String::new()] {
            let w = Piece { key: "1d2d6d884e1d19a3".into(), title, line: Some("x ".repeat(300)), by: "林".repeat(80), root: format!("0x{}", "ab".repeat(20)), verified: true, face: None, facts: vec!["GitHub".into(), "2026-09-30".into(), "12 个版本已核验".into()], cover: None };
            for cover in [None, Some(image::RgbImage::new(600, 530))] { assert!(draw_piece(&w, None, cover).unwrap().starts_with(b"\x89PNG")); }
        }
        let f = &faces()[2];
        let l = wrapped(f, &format!("ab {}", "c".repeat(60)), 50.0, 456.0, 3);
        assert!(l.len() == 3 && l.iter().all(|l| f.width(l, 50.0, 0.0) <= 456.0), "{l:?}");
    }
    #[test]
    fn a_card_of_anybody_can_be_drawn() {
        for (name, bio) in [("A".repeat(200), "x".repeat(400)), (String::new(), String::new()), ("עדה".into(), "🌿".into())] {
            let w = Who { key: format!("0x{}", "ab".repeat(20)), name, handle: None, bio: Some(bio), verified: true, on: vec!["a.very.long.site.example.org".into(); 4], face: None };
            assert!(draw(&w, None).unwrap().starts_with(b"\x89PNG"));
        }
    }
}
