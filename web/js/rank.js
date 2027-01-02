/* 推荐与搜索，全在这台设备上算。算法本身在 pick.js，这里是交给它的东西、读者写的兴趣，和换成自己的算法。 */
import { store, nowS } from './util.js';
import { rank } from './pick.js';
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

/* 交给算法的，都在这里。用站上的那一份，或读者自己写的 */
export const own = { get: () => store.get('rank', null), set: c => store.set('rank', c), drop: () => store.del('rank') };
export function facts({ authors, projects }, mine) {
  const now = Math.floor(nowS()), dice = store.get('dice') || (() => { const d = Math.random().toString(36).slice(2); store.set('dice', d); return d; })(), r = rule.get();
  return { now, day: new Date(now * 1000).toISOString().slice(0, 10), dice, size: 20, rule: { yes: r.yes, no: r.no, kinds: r.kinds }, seen: seen.all(), not: nope.all(), subs: mine.subs || [], supports: mine.supports || [], saves: mine.saves || [], likes: mine.likes || [], authors: authors.map(a => ({ root: a.root, name: a.name, backs: a.backs })), projects: projects.map(p => ({ id: p.id, root: p.root, works: p.works })) };
}
/* 自己的算法跑在隔离的线程里，两秒没有结果就停 */
export const run = (code, works, at) => new Promise((ok, no) => {
  let w, t; const end = (f, x) => { clearTimeout(t); w?.terminate(); f(x); }; try { w = new Worker('/js/apart.js'); } catch (e) { return no(e); } t = setTimeout(() => end(no, new Error('slow')), 2000);
  w.onmessage = e => e.data.ok ? end(ok, e.data.ok) : end(no, new Error(e.data.bad)); w.onerror = e => { e.preventDefault?.(); end(no, new Error(e.message || 'worker')); }; w.postMessage({ code, works, at });
});
/* 今天的一批。自己的算法出了错，就用站上的，并把错交回去让人看见 */
export async function today(dir, mine) {
  const at = facts(dir, mine), by = new Map(dir.works.map(w => [w.id, w])), code = own.get(); let l, bad = null; if (code) try { l = await run(code, dir.works, at); } catch (e) { bad = e.message; }
  const had = new Set(); return { list: (l || rank(dir.works, at)).filter(x => by.has(x.id) && !had.has(x.id) && had.add(x.id)).slice(0, 60).map(x => ({ w: by.get(x.id), why: x.why })), bad };
}
/* 找：词都要对上，标题与主题在前，作者名在后 */
export function search(q, { works, authors }) {
  const ws = q.trim().toLowerCase().split(/\s+/).map(x => x.replace(/^@(?=.)/, '')).filter(Boolean); if (!ws.length) return { works: [], authors: [] };
  const all = ws.length === 1 && ws[0].length > 4 ? (() => { const p = parse(q); return p.yes.length ? p : { yes: ws, no: [], kinds: [] }; })() : { yes: ws, no: [], kinds: [] };
  const w = works.map(w => { const h = text(w); if (all.no.some(x => fits(x, h))) return null; let s = 0; for (const x of all.yes) { const f = fits(x, h); if (!f) return null; s += f + (w.title.toLowerCase().includes(x) ? .5 : 0); } if (all.kinds.length && !all.kinds.includes(w.kind)) s -= .5; return { w, s }; }).filter(Boolean).sort((a, b) => b.s - a.s || (b.w.published || 0) - (a.w.published || 0)).slice(0, 60).map(x => x.w);
  const a = authors.filter(a => { const h = [a.name, ...(a.also || []), a.bio, ...a.accounts.flatMap(x => [x.handle, x.display])].join(' ').toLowerCase(); return all.yes.every(x => fits(x, h)); }).slice(0, 20);
  return { works: w, authors: a };
}
