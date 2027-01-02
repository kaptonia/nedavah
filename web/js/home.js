import { renew, el, put, api, icon, btn, S, toast, why, sheet, act, errLine, field, bones, empty, closeAll, avatar, tick, wears, pname, published, clearErr, menu, store, nowS, ApiError, small } from './util.js';
import { me, openLogin, onMe } from './session.js';
import { live } from './live.js';
import { go, title } from './main.js';
import * as rank from './rank.js'; import { APP } from './install.js';
let dir = null, at = 0;
export async function directory(force) { if (dir && !force && Date.now() - at < 60000) return dir; const [w, a, p] = await Promise.all([api('/works'), api('/authors'), api('/projects')]); at = Date.now(); return dir = { works: w.works, authors: a.authors, projects: p.projects }; }
export const mine = async () => me.v ? api('/me/lists') : { saves: [], likes: [], supports: [], subs: [], authors: [] };
/* 「推荐」与「订阅」哪个在前：登录后记在账号里 */
export const first = () => (me.v ? me.v.home : store.get('home')) === 'subs' ? 'subs' : 'picks';
export async function setFirst(k) { if (me.v) me.v = await api('/me', { method: 'PUT', body: { home: k } }); else store.set('home', k); }

/* 贴进来的、打进来的，都走这里 */
export async function open(text) {
  if (!/https?:\/\/|^\s*[\w-]+(\.[\w-]+)+\/|zikaron:0x|^\s*0x[0-9a-f]{40}\s*$/i.test(text)) { if (location.pathname !== '/') go('/'); return find(text); }
  const s = sheet({ title: S.home.reading, body: el('div', { class: 'wait' }, el('i', { class: 'spin' })) });
  try { const r = await api('/open', { method: 'POST', body: { text } }); s.close(); go(r.work ? '/w/' + r.work : '/a/' + r.author); } catch (e) {
    if (e.code === 'E_NOT_LINK') { s.close(); if (location.pathname !== '/') go('/'); return find(text); } if (e.code === 'E_OWN') { s.close(); const m = /https?:\/\/[^/]+(\/\S*)/.exec(text); return go(m ? m[1] : '/'); }
    if (e.code === 'E_NOT_HERE') return s.draw({ title: S.home.nothing, body: el('p', { class: 'say' }, S.home.notHere), foot: [btn(S.close, () => s.close()), el('a', { class: 'btn', href: me.v?.root ? '/a/' + me.v.root : '/become' }, me.v?.root ? S.post.go : S.nav.become)] });
    s.draw({ title: S.home.cannot, body: el('p', { class: 'say' }, why(e)), foot: [btn(S.close, () => s.close()), ['E_UNREAD', 'E_NET'].includes(e.code) ? btn(S.retry, () => { s.close(); open(text); }, 'primary') : null] });
  }
}
/* 添加作品：已核验账号的链接最显眼；其余的在本站写 */
export function post() {
  let recs = null, s; const i = el('input', { class: 'inp', placeholder: 'https://', name: 'url', autofocus: true }), more = el('details', { class: 'withrecs', ontoggle: async e => { if (e.currentTarget.open && !recs) { const d = e.currentTarget, m = await import('./records.js'); recs = m.chooser(); d.append(recs.node); } } }, el('summary', {}, icon('seal', 17), S.recs.withWork, icon('down', 15)));
  const put2 = async () => {
    clearErr(s.box); const url = i.value.trim(); if (!url) return i.focus(); const c = recs?.chosen(); let r;
    try { r = await api('/works', { method: 'POST', body: { url } }); } catch (e) {
      /* 不是已核验平台上的：看看能不能作为外部链接，在本站建一页 */
      if (!['E_NOT_YOURS', 'E_UNREAD', 'E_GONE', 'E_WORK_LINK'].includes(e.code)) throw e; let x = null; try { x = await api('/posts/look', { method: 'POST', body: { url, main: true } }); } catch (o) { throw ['E_PLATFORM_LINK', 'E_NOT_YOURS'].includes(o.code) ? o : e; } if (!x || x.card) throw e; s.close(); return go('/w/new?link=' + encodeURIComponent(x.link));
    }
    await directory(true).catch(() => { }); /* 作品已经收下；记录没放上的，说明原因，去内页再放 */ let fail = null; if (c) try { await api(`/works/${r.work}/records`, { method: 'POST', body: c }); } catch (e) { fail = e; } s.close(); go(`/w/${r.work}` + (fail ? '/records' : '')); if (fail) toast(why(fail), 5000);
  };
  s = sheet({ title: S.post.go, body: [field(S.post.label, i, S.post.hint), more, errLine(), el('div', { class: 'orline' }, el('span', {}, S.post.or)), el('button', { type: 'button', class: 'herekey', onclick: () => { s.close(); go('/w/new'); } }, icon('edit', 20), el('span', {}, el('b', {}, S.post.here), el('small', {}, S.post.hereSay)), icon('go', 18))], foot: [btn(S.cancel, () => s.close()), act(S.post.put, put2)] }); i.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); s.box.querySelector('footer .primary').click(); } }); i.focus();
}

export const meta = w => el('span', { class: 'meta' }, el('span', { class: 'by' }, w.authorName || w.handle || S.someone, tick(w.root), wears(dir?.authors.find(a => a.root === w.root))), el('span', {}, pname(w.platform)), published(w) && el('time', {}, published(w).slice(0, 10)));
export function cover(w) { const g = { repo: 'branch', gist: 'branch', post: 'chat', track: 'bell', artwork: 'image', pictures: 'image', article: 'book', page: 'book', link: 'link', video: 'play', short: 'play', live: 'play' }[w.kind] || 'image'; const c = el('span', { class: 'cover p-' + w.platform, 'aria-hidden': 'true' }, icon(g, 28, 1.4)); if (w.thumb || w.picture) { const i = el('img', { src: small(w.thumb || w.picture), alt: '', loading: 'lazy', referrerpolicy: 'no-referrer' }); i.addEventListener('error', () => i.remove()); c.append(i); } return c; }
export const row = (w, why, more) => el('article', { class: 'item' }, el('a', { class: 'hit', href: '/w/' + w.id }, cover(w), el('span', { class: 'txt' }, el('b', {}, w.title), w.line && el('span', { class: 'line1' }, w.line), meta(w), why && el('span', { class: 'why' }, why))), more);
export const authorRow = a => el('a', { class: 'person line', href: '/a/' + a.root }, avatar(a, 44), el('div', {}, el('b', {}, el('bdi', {}, a.name || a.root.slice(0, 10)), tick(true), wears(a)), el('small', {}, a.accounts.map(x => pname(x.platform)).join(' · '))), icon('go', 18));

/* 每天换一次次序，人人不同，不代表什么 */
const roll = t => { let h = 2166136261; for (let i = 0; i < t.length; i++) { h ^= t.charCodeAt(i); h = Math.imul(h, 16777619); } return h >>> 0; }, turned = (l, key) => { const d = new Date(nowS() * 1000).toISOString().slice(0, 10) + (store.get('dice') || ''); return l.map(x => [roll(key(x) + d), x]).sort((a, b) => a[0] - b[0]).map(x => x[1]); };
export const topicLink = t => el('a', { class: 'chip still', href: '/topic?t=' + encodeURIComponent(t) }, t);
let box, bar, query = '', off = [];
export function find(q) { query = q; const i = document.querySelector('.ask textarea'); if (i) { i.value = q; draw(); } }
const asked = () => { const v = new URLSearchParams(location.search).get('v'); return ['picks', 'subs', 'projects'].includes(v) ? v : first(); };
async function draw() {
  if (!box?.isConnected) return; off.forEach(f => f()); off = []; const v = query ? null : asked(); tabs(v); if (box.childNodes.length && box.dataset.v !== String(v)) return renew(box, n => { box = n; n.dataset.v = String(v); return fill(n, v); }); if (!box.childNodes.length) put(box, bones(4)); box.dataset.v = String(v); return fill(box, v);
}
async function fill(b, v) {
  if (!b.childNodes.length) put(b, bones(4));
  try { if (query) { const d = await directory(), r = rank.search(query, d); if (b.isConnected && query) put(b, el('div', { class: 'bar' }, el('h2', {}, S.home.found(query)), btn(S.home.clear, () => { query = ''; document.querySelector('.ask textarea').value = ''; draw(); }, 'ghost sm')), r.authors.length ? el('div', { class: 'list' }, r.authors.map(authorRow)) : null, r.works.length ? el('div', { class: 'list' }, r.works.map(w => row(w))) : null, !r.works.length && !r.authors.length && empty(S.home.nothing)); } else await { picks, subs, projects }[v](b); }
  catch (e) { if (b.isConnected) put(b, empty(why(e), btn(S.retry, draw))); if (!(e instanceof ApiError)) console.error(e); }
}
const still = (b, v) => b.isConnected && !query && b.dataset.v === v;
function tabs(v) {
  if (!v) return put(bar); const f = first(), dot = el('i', { class: 'dot2', hidden: true });
  put(bar, el('nav', { class: 'tabs' }, [f, f === 'picks' ? 'subs' : 'picks', 'projects'].map(k => el('a', { href: k === f ? '/' : '/?v=' + k, class: k === v ? 'on' : '', 'aria-current': k === v ? 'page' : null, onclick: e => { if (e.metaKey || e.ctrlKey) return; e.preventDefault(); e.stopPropagation(); history.replaceState(history.state, '', k === f ? '/' : '/?v=' + k); draw(); } }, S.home.tab[k], k === 'subs' && dot))), el('a', { class: 'btn ghost sm', href: '/tune', 'aria-label': S.home.tune }, icon('tune', 17), el('span', {}, S.home.tune)));
  if (me.v && v !== 'subs') api('/me/stream').then(r => { dot.hidden = !(r.works[0]?.added > store.get('stream', 0)); }).catch(() => { });
}
/* 推荐 */
async function picks(b) {
  const [d, m] = await Promise.all([directory(), mine()]), { list, bad } = await rank.today(d, m); if (!still(b, 'picks')) return;
  const a = new Map(d.authors.map(x => [x.root, x])), p = new Map(d.projects.map(x => [x.id, x])), name = r => a.get(r)?.name || S.someone, R = rank.rule.get(), y = S.home.why, W = { said: v => y.said(v), kind: v => y.said(S.kind[v] || v), sub: v => y.sub(name(v)), subProject: v => y.subProject(p.get(v)?.title || ''), support: v => y.support(name(v)), via: v => y.via(name(v)), seenTopic: v => y.seenTopic(v), topic: v => y.topic(v), likedTopic: v => y.likedTopic(v), read: () => y.read, turn: () => R.text || m.supports.length || m.subs.length ? y.turn : y.turn0, new: () => y.new };
  const say = w => Array.isArray(w) ? W[w[0]]?.(w[1]) : w, item = ({ w, why }) => { const e = row(w, say(why), el('button', { type: 'button', class: 'iconbtn', 'aria-label': S.more, onclick: x => menu(x.currentTarget, [{ text: S.home.not, icon: 'x', go: () => { rank.nope.add(w.id); e.classList.add('gone'); setTimeout(() => e.remove(), 220); } }, { text: S.home.source, icon: 'out', go: () => window.open(w.url, '_blank', 'noopener,noreferrer') }]) }, icon('more'))); return e; };
  const n = new Map(); for (const w of d.works) for (const t of w.topics || []) n.set(t, (n.get(t) || 0) + 1); const topics = turned([...n.keys()].filter(t => n.get(t) > 1), t => t).slice(0, 10);
  put(b, bad && el('p', { class: 'note' }, icon('warn', 17), S.tune.fell(bad === 'slow' ? S.tune.slow : bad), el('a', { href: '/tune' }, S.edit)), topics.length > 2 && el('div', { class: 'topics' }, topics.map(topicLink)), list.length ? [el('div', { class: 'list' }, list.slice(0, 5).map(item)), meet(d, m), list.length > 5 && el('div', { class: 'list' }, list.slice(5).map(item)), el('p', { class: 'end' }, S.home.end)] : empty(S.home.start));
}
/* 认识创作者：每天几位，订阅过的不再介绍 */
function meet(d, m) {
  const near = new Set(m.subs.filter(s => !s.project).map(s => s.root)), of = r => d.works.filter(w => w.root === r), l = turned(d.authors.filter(a => a.root !== me.v?.root && !near.has(a.root) && of(a.root).length), a => a.root + 'meet').sort((a, b) => !!b.bio - !!a.bio).slice(0, 3); if (l.length < 2) return null;
  return el('section', { class: 'meet' }, el('h2', {}, S.home.meet), el('div', { class: 'rail' }, l.map(a => el('a', { href: '/a/' + a.root }, el('span', { class: 'person' }, avatar(a, 42), el('span', {}, el('b', {}, el('bdi', {}, a.name || S.someone), tick(true)), el('small', {}, a.accounts.map(x => pname(x.platform)).join(' · ')))), el('span', { class: 'bio' }, a.bio || of(a.root)[0].title), el('span', { class: 'three' }, of(a.root).sort((x, y) => !!(y.thumb || y.picture) - !!(x.thumb || x.picture)).slice(0, 3).map(cover))))));
}
/* 订阅：订阅的作者与项目的新作，按时间排，一件不漏 */
async function subs(b) {
  if (!me.v) return put(b, empty(S.home.subsLogin, btn(S.in.go, () => openLogin(), 'primary'))); let r = await api('/me/stream'); if (!still(b, 'subs')) return; await directory().catch(() => { }); if (r.works[0]) store.set('stream', r.works[0].added);
  const list = el('div', { class: 'list' }), foot = el('div', { class: 'center' }), more = () => { list.append(...r.works.map(w => row(w, w.project && S.home.why.subProject(w.project.title)))); put(foot, r.next && act(S.more2, async () => { r = await api('/me/stream?before=' + r.next); more(); }, 'ghost')); }; more();
  put(b, r.works.length ? [list, foot] : empty(r.subs ? S.home.subsNone : S.home.subsEmpty)); const l = (await mine()).subs, again = () => { clearTimeout(again.t); again.t = setTimeout(() => still(b, 'subs') && draw(), 400); }, roots = new Set(l.map(s => s.root)); if (!still(b, 'subs')) return; off.push(...[...roots].slice(0, 80).map(x => live.topic('author:' + x)), live.on('author', d => roots.has(d.root) && again()), live.on('sub', again));
}
/* 项目 */
async function projects(b) {
  const { pcover } = await import('./projects.js'), l = turned((await directory()).projects, p => p.id); if (!still(b, 'projects')) return; let n = 0; const g = el('div', { class: 'pcards' }), foot = el('div', { class: 'center' }), more = () => { g.append(...l.slice(n, n += 20).map(p => el('a', { class: 'pcard', href: '/p/' + p.id }, pcover(p), el('b', {}, p.title), p.about && el('span', { class: 'line2' }, p.about.split('\n')[0]), el('span', { class: 'by' }, avatar(p.author, 22), el('bdi', {}, p.author.name || S.someone), el('small', {}, S.proj.count(p.count)))))); put(foot, n < l.length && btn(S.more2, more, 'ghost')); }; more(); put(b, l.length ? [g, foot] : empty(S.home.noProjects));
}
/* 一个主题下的作品 */
export async function topic(page) {
  const t = (new URLSearchParams(location.search).get('t') || '').slice(0, 40), host = el('div', { class: 'wrap col' }); put(page, host); title(t); put(host, bones(4)); let d; try { d = await directory(); } catch (e) { return put(host, empty(why(e))); } const l = d.works.filter(w => (w.topics || []).includes(t)).sort((a, b) => (b.published || b.added) - (a.published || a.added));
  put(host, el('h1', { class: 'ptitle' }, t), l.length ? el('div', { class: 'list' }, l.map(w => row(w))) : empty(S.home.nothing));
}
export default async function (page) {
  title(''); const t = el('textarea', { rows: 1, placeholder: S.home.ask, 'aria-label': S.home.ask, enterkeyhint: 'go', autocomplete: 'off', spellcheck: 'false' }), fire = () => { const v = t.value.trim(); if (!v) return t.focus(); query = ''; open(v); };
  const size = () => { t.style.height = 'auto'; t.style.height = Math.min(t.scrollHeight, 140) + 'px'; }; t.addEventListener('input', () => { size(); if (query && !t.value.trim()) { query = ''; draw(); } }); t.addEventListener('keydown', e => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); fire(); } }); t.addEventListener('paste', () => setTimeout(() => { if (/https?:\/\/\S+/.test(t.value) && t.value.trim().split(/\s+/).length < 12) fire(); }));
  bar = el('div', { class: 'homebar' }); box = el('section', { class: 'today' }); if (query) { t.value = query; }
  put(page, el('div', { class: 'wrap col' }, el('section', { class: 'hero' }, el('h1', {}, el('span', {}, S.home.h1), el('span', {}, S.home.h2)), el('form', { class: 'ask', onsubmit: e => { e.preventDefault(); fire(); } }, APP && icon('search', 20), t, el('button', { class: 'btn primary', 'aria-label': S.home.go }, icon('go', 20, 2.2)))), bar, box));
  await draw(); const o = onMe(draw); return () => { o(); off.forEach(f => f()); off = []; };
}
