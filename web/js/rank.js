/* 今天为你挑的一批。全在这台设备上算：输入是站点公开的目录、你自己说的兴趣、你支持关注的人、你收藏点赞的作品、
   你打开过什么。不看金额、人数、停留时长，也没有付费的位置。这份代码就是站上运行的那一份。 */
import { store, nowS } from './util.js';
const DAY = 86400;
const hash = t => { let h = 2166136261; for (let i = 0; i < t.length; i++) { h ^= t.charCodeAt(i); h = Math.imul(h, 16777619); } return (h >>> 0) / 4294967296; };
/* 一句话变成规则：「想看」与「不看」两边的词，加上形式。变成什么样都摊开给人改。 */
/* 英文按整词认：piano 里的 no、history 里的 to 不算数 */
const KIND = [[/长视频|視頻|视频|\bvideos?\b/i, 'video'], [/短视频|\bshorts?\b/i, 'short'], [/文章|长文|\b(?:articles?|essays?)\b/i, 'article'], [/音乐|歌|\b(?:music|songs?)\b/i, 'track'], [/代码|开源|仓库|\b(?:code|repos?|repositor(?:y|ies)|open.?source)\b/i, 'repo'], [/插画|画|\b(?:illustrations?|artworks?)\b/i, 'artwork']];
const NOT = /(?:但|但是)?(?:不要|不看|不想看|别推|别给我|除了|讨厌)|\b(?:but\s+)?(?:no|not|without|except|don'?t (?:want|show))\b/i, FILL = /^(?:(?:我|想看|想|要|看|喜欢|关于|有关|多|一些|一点|多一点|的|和|与|及|还有|以及|最好|是)|(?:i|want|to|see|watch|read|like|about|more|some|and|or|the|a|an|please)(?=\s|$)\s*)+|(?:的|之类|这类|等|方面|相关|内容|东西|\s(?:stuff|things))+$/gi;
export function parse(text) {
  const r = { yes: [], no: [], kinds: [] };
  for (const part of text.split(/[，。；;\n、,.!！]+/)) {
    let sign = 'yes', rest = part.trim(); const m = NOT.exec(rest), bits = m ? [[rest.slice(0, m.index), 'yes'], [rest.slice(m.index + m[0].length), 'no']] : [[rest, sign]];
    for (let [t, s] of bits) { if (s === 'yes') for (const [re, k] of KIND) if (re.test(t)) { if (!r.kinds.includes(k)) r.kinds.push(k); t = t.replace(re, ' '); } for (let w of t.split(/\s+|和|与|以及|还有|或|\band\b|\bor\b/i)) { w = w.trim(); for (let i = 0; i < 3; i++) w = w.replace(FILL, '').trim(); if (w.length > 1 && w.length < 30 && !r[s].includes(w)) r[s].push(w.toLowerCase()); } }
  } return r;
}
const bits = w => { const o = new Set(); if (/[\u3400-\u9fff]/.test(w)) for (let i = 0; i + 2 <= w.length; i++) o.add(w.slice(i, i + 2)); return o; };
/* 一个词与一件作品合不合：整词算 1，中日韩词按相邻两字有六成在内算一半 */
export function fits(word, hay) { if (hay.includes(word)) return 1; const b = bits(word); if (word.length < 3 || !b.size) return 0; let n = 0; for (const x of b) if (hay.includes(x)) n++; return n / b.size >= .6 ? .5 : 0; }
const text = w => [w.title, w.line || '', (w.topics || []).join(' '), w.authorName || '', w.handle || ''].join(' ').toLowerCase();
export const rule = { get: () => store.get('rule', { text: '', yes: [], no: [], kinds: [] }), set: r => store.set('rule', r) };
export const seen = { all: () => store.get('seen', []), add(w) { const s = seen.all().filter(x => x[0] !== w.id); s.unshift([w.id, Math.floor(nowS()), w.root || w.platform + ':' + w.handle, (w.topics || []).slice(0, 4)]); store.set('seen', s.slice(0, 200)); }, clear: () => store.del('seen') };
export const nope = { all: () => store.get('nope', []), add(id) { store.set('nope', [id, ...nope.all()].slice(0, 500)); } };
const by = w => w.root || w.platform + ':' + (w.handle || w.id);

/* works、authors 是公开目录；mine 是 {follows, saves, likes, supports} */
export function today({ works, authors, mine = {}, now = nowS(), size = 20, r = rule.get(), hist = seen.all(), no = nope.all(), who = store.get('dice') || (() => { const d = Math.random().toString(36).slice(2); store.set('dice', d); return d; })() }) {
  const date = new Date(now * 1000).toISOString().slice(0, 10), au = new Map(authors.map(a => [a.root, a])), sup = new Set(mine.supports || []), fol = new Set(mine.follows || []), saved = new Set(mine.saves || []), liked = new Set(mine.likes || []), hid = new Set(no), opened = new Map(hist.map(h => [h[0], h[1]]));
  /* 我支持的人又公开支持了谁 */
  const via = new Map(); for (const s of [...sup, ...fol]) for (const b of au.get(s)?.backs || []) if (!sup.has(b) && !fol.has(b) && !via.has(b)) via.set(b, s);
  /* 主题的分从哪来记在一起：收藏来的与看过来的，理由说得不一样。看的是你自己点过的赞，一件作品有多少人赞不看 */
  const taste = new Map(), kept = new Set(), fond = new Set(), likes = new Map(); for (const w of works) if (liked.has(w.id) && !saved.has(w.id)) for (const t of w.topics || []) { taste.set(t, (taste.get(t) || 0) + .6); fond.add(t); } for (const w of works) if (saved.has(w.id)) for (const t of w.topics || []) { taste.set(t, (taste.get(t) || 0) + 1); kept.add(t); } for (const [, at, a, ts] of hist) { const f = .5 ** ((now - at) / (14 * DAY)); likes.set(a, (likes.get(a) || 0) + f); for (const t of ts || []) taste.set(t, (taste.get(t) || 0) + .3 * f); }
  const out = [];
  for (const w of works) {
    if (hid.has(w.id)) continue; const hay = text(w), a = by(w); if (r.no.some(x => fits(x, hay))) continue; let s = 0, why = null; const add = (n, k) => { if (n > 0) { s += n; if (!why || n > why[0]) why = [n, ...k]; } };
    let best = 0, hit; for (const x of r.yes) { const f = fits(x, hay); if (f > best) { best = f; hit = x; } } add(best * 3, ['said', hit]); if (r.kinds.includes(w.kind)) { if (r.yes.length) s += .8; else add(1.2, ['kind', w.kind]); }
    if (w.root) { if (sup.has(w.root)) add(2, ['support', w.root]); else if (fol.has(w.root)) add(1.8, ['follow', w.root]); else if (via.has(w.root)) add(1.6, ['via', via.get(w.root)]); }
    let t = 0, tt; for (const x of w.topics || []) if ((taste.get(x) || 0) > t) { t = taste.get(x); tt = x; } add(Math.min(t, 2) * .5, [kept.has(tt) ? 'topic' : fond.has(tt) ? 'likedTopic' : 'seenTopic', tt]); add(Math.min(likes.get(a) || 0, 2) * .3, ['read', a]);
    if (!s) continue; if (opened.has(w.id)) s *= .25; s += .5 * .5 ** (Math.max(0, now - (w.published || w.added)) / (30 * DAY)); s *= .8 + .4 * hash(w.id + date + who); out.push({ w, s, why });
  }
  out.sort((x, y) => y.s - x.s || (x.w.id < y.w.id ? -1 : 1));
  /* 兴趣之外：只从核验过的作者里轮，按人轮，一人一份；新人与久不见的人机会一样 */
  const turn = authors.map(x => [hash(x.root + date + who), x.root]).sort((x, y) => x[0] - y[0]).map(x => x[1]), rest = [];
  for (const root of turn) { const c = works.filter(w => w.root === root && !hid.has(w.id) && !opened.has(w.id) && !r.no.some(x => fits(x, text(w)))); if (c.length) rest.push({ w: c[Math.floor(hash(root + date) * c.length)], why: [0, 'turn'] }); }
  const pick = [], had = new Set(), count = new Map(); const take = x => { if (!x || had.has(x.w.id) || (count.get(by(x.w)) || 0) >= 2) return false; had.add(x.w.id); count.set(by(x.w), (count.get(by(x.w)) || 0) + 1); pick.push(x); return true; };
  let i = 0, j = 0; while (pick.length < size && (i < out.length || j < rest.length)) { if (pick.length % 5 === 4 || i >= out.length) { while (j < rest.length && !take(rest[j++])); if (i >= out.length && j >= rest.length) break; if (pick.length % 5 !== 4 && i >= out.length) continue; if (pick.length % 5 === 4 && i < out.length) while (i < out.length && !take(out[i++])); } else while (i < out.length && !take(out[i++])); }
  /* 目录还小：补上最近加进来的 */
  for (const w of [...works].sort((x, y) => y.added - x.added)) { if (pick.length >= Math.min(size, 12)) break; if (!hid.has(w.id) && !r.no.some(x => fits(x, text(w)))) take({ w, why: [0, 'new'] }); }
  return pick.map(({ w, why }) => ({ w, why: why?.slice(1) || ['new'] }));
}
/* 找：词都要对上，标题与主题在前，作者名在后 */
export function search(q, { works, authors }) {
  const ws = q.trim().toLowerCase().split(/\s+/).filter(Boolean); if (!ws.length) return { works: [], authors: [] };
  const all = ws.length === 1 && ws[0].length > 4 ? (() => { const p = parse(q); return p.yes.length ? p : { yes: ws, no: [], kinds: [] }; })() : { yes: ws, no: [], kinds: [] };
  const w = works.map(w => { const h = text(w); if (all.no.some(x => fits(x, h))) return null; let s = 0; for (const x of all.yes) { const f = fits(x, h); if (!f) return null; s += f + (w.title.toLowerCase().includes(x) ? .5 : 0); } if (all.kinds.length && !all.kinds.includes(w.kind)) s -= .5; return { w, s }; }).filter(Boolean).sort((a, b) => b.s - a.s || (b.w.published || 0) - (a.w.published || 0)).slice(0, 60).map(x => x.w);
  const a = authors.filter(a => { const h = [a.name, a.bio, ...a.accounts.flatMap(x => [x.handle, x.display])].join(' ').toLowerCase(); return all.yes.every(x => fits(x, h)); }).slice(0, 20);
  return { works: w, authors: a };
}
