import { el, put, api, icon, btn, S, toast, why, sheet, act, errLine, field, bones, empty, closeAll, avatar, tick, wears, pname, published, clearErr, menu } from './util.js';
import { me, needLogin, onMe } from './session.js';
import { go, title } from './main.js';
import * as rank from './rank.js';
let dir = null, at = 0;
export async function directory(force) { if (dir && !force && Date.now() - at < 60000) return dir; const [w, a] = await Promise.all([api('/works'), api('/authors')]); at = Date.now(); return dir = { works: w.works, authors: a.authors }; }
export const mine = async () => me.v ? api('/me/lists') : { follows: [], saves: [], likes: [], supports: [] };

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
/* 作者贴自己的作品 */
export function post() {
  const i = el('input', { class: 'inp', placeholder: 'https://', name: 'url', autofocus: true }), s = sheet({ title: S.post.go, body: [field(S.post.label, i, S.post.hint), errLine()], foot: [btn(S.cancel, () => s.close()), act(S.post.put, async () => { clearErr(s.box); if (!i.value.trim()) return i.focus(); const r = await api('/works', { method: 'POST', body: { url: i.value } }); await directory(true).catch(() => { }); s.close(); go('/w/' + r.work); })] }); i.focus();
}

export const meta = w => el('span', { class: 'meta' }, el('span', { class: 'by' }, w.authorName || w.handle || S.someone, tick(w.root), wears(dir?.authors.find(a => a.root === w.root))), el('span', {}, pname(w.platform)), published(w) && el('time', {}, published(w).slice(0, 10)));
export function cover(w) { const g = { repo: 'branch', gist: 'branch', post: 'chat', track: 'bell', artwork: 'image', article: 'book', page: 'book' }[w.kind] || 'image'; const c = el('span', { class: 'cover p-' + w.platform, 'aria-hidden': 'true' }, icon(g, 28, 1.4)); if (w.thumb || w.picture) { const i = el('img', { src: w.thumb || w.picture, alt: '', loading: 'lazy', referrerpolicy: 'no-referrer' }); i.addEventListener('error', () => i.remove()); c.append(i); } return c; }
export const row = (w, why, more) => el('article', { class: 'item' }, el('a', { class: 'hit', href: '/w/' + w.id }, cover(w), el('span', { class: 'txt' }, el('b', {}, w.title), w.line && el('span', { class: 'line1' }, w.line), meta(w), why && el('span', { class: 'why' }, why))), more);
export const authorRow = a => el('a', { class: 'person line', href: '/a/' + a.root }, avatar(a, 44), el('div', {}, el('b', {}, el('bdi', {}, a.name || a.root.slice(0, 10)), tick(true), wears(a)), el('small', {}, a.accounts.map(x => pname(x.platform)).join(' · '))), icon('go', 18));

let box, query = '';
export function find(q) { query = q; const i = document.querySelector('.ask textarea'); if (i) { i.value = q; draw(); } }
async function draw() {
  if (!box?.isConnected) return; const b = box; if (!b.childNodes.length) put(b, bones(4));
  let d, m; try { [d, m] = await Promise.all([directory(), mine()]); } catch (e) { return put(b, empty(why(e), btn(S.retry, draw))); } if (!b.isConnected) return;
  if (query) { const r = rank.search(query, d); return put(b, el('div', { class: 'bar' }, el('h2', {}, S.home.found(query)), btn(S.home.clear, () => { query = ''; document.querySelector('.ask textarea').value = ''; draw(); }, 'ghost sm')), r.authors.length ? el('div', { class: 'list' }, r.authors.map(authorRow)) : null, r.works.length ? el('div', { class: 'list' }, r.works.map(w => row(w))) : null, !r.works.length && !r.authors.length && empty(S.home.nothing)); }
  const a = new Map(d.authors.map(x => [x.root, x])), l = rank.today({ ...d, mine: m }), name = r => a.get(r)?.name || S.someone, R = rank.rule.get();
  const say = ([k, v]) => ({ said: () => S.home.why.said(v), kind: () => S.home.why.said(S.kind[v] || v), support: () => S.home.why.support(name(v)), follow: () => S.home.why.follow(name(v)), via: () => S.home.why.via(name(v)), seenTopic: () => S.home.why.seenTopic(v), topic: () => S.home.why.topic(v), likedTopic: () => S.home.why.likedTopic(v), read: () => S.home.why.read, turn: () => R.text || m.supports.length || m.follows.length ? S.home.why.turn : S.home.why.turn0, new: () => S.home.why.new })[k]();
  put(b, el('div', { class: 'bar' }, el('h2', {}, S.home.today), btn([icon('tune', 17), R.text ? S.home.taste : S.home.tasteSet], taste, 'ghost sm')),
    l.length ? [el('div', { class: 'list' }, l.map(({ w, why }) => { const e = row(w, say(why), el('button', { type: 'button', class: 'iconbtn', 'aria-label': S.more, onclick: x => menu(x.currentTarget, [{ text: S.home.not, icon: 'x', go: () => { rank.nope.add(w.id); e.classList.add('gone'); setTimeout(() => e.remove(), 220); } }, { text: S.home.source, icon: 'out', go: () => window.open(w.url, '_blank', 'noopener,noreferrer') }]) }, icon('more'))); return e; })), el('p', { class: 'end' }, S.home.end)] : empty(S.home.start));
}
/* 我的兴趣：一句话变规则，变成了什么摊开给人改 */
function taste() {
  const r = structuredClone(rank.rule.get()), t = el('textarea', { class: 'ta', rows: 3, maxlength: 300, placeholder: S.taste.hint }, r.text), out = el('div', { class: 'rules' });
  const chips = (k, label, name = x => x) => r[k].length ? el('div', { class: 'chips' }, el('span', { class: 'k' }, label), r[k].map(x => el('button', { type: 'button', class: 'chip', 'aria-label': S.remove + ' ' + name(x), onclick: () => { r[k] = r[k].filter(y => y !== x); paint(); } }, name(x), icon('x', 13)))) : null;
  const paint = () => put(out, chips('yes', S.taste.yes), chips('kinds', S.taste.kinds, k => S.kind[k] || k), chips('no', S.taste.no)); t.addEventListener('input', () => { Object.assign(r, rank.parse(t.value)); paint(); }); paint();
  const s = sheet({ title: S.home.taste, body: [t, out, el('div', { class: 'box flat' }, el('div', { class: 'row' }, el('span', { class: 'v' }, S.taste.seen(rank.seen.all().length)), btn(S.taste.forget, e => { rank.seen.clear(); toast(S.taste.forgot); s.close(); draw(); }, 'ghost sm'))), el('p', { class: 'hint' }, S.taste.local)], foot: [btn(S.cancel, () => s.close()), btn(S.save, () => { rank.rule.set({ ...r, text: t.value.trim() }); s.close(); draw(); }, 'primary')] }); t.focus();
}
export default async function (page) {
  title(''); const t = el('textarea', { rows: 1, placeholder: S.home.ask, 'aria-label': S.home.ask, enterkeyhint: 'go', autocomplete: 'off', spellcheck: 'false' }), fire = () => { const v = t.value.trim(); if (!v) return t.focus(); query = ''; open(v); };
  const size = () => { t.style.height = 'auto'; t.style.height = Math.min(t.scrollHeight, 140) + 'px'; }; t.addEventListener('input', () => { size(); if (query && !t.value.trim()) { query = ''; draw(); } }); t.addEventListener('keydown', e => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); fire(); } }); t.addEventListener('paste', () => setTimeout(() => { if (/https?:\/\/\S+/.test(t.value) && t.value.trim().split(/\s+/).length < 12) fire(); }));
  box = el('section', { class: 'today', 'aria-live': 'polite' }); if (query) { t.value = query; }
  put(page, el('div', { class: 'wrap col' }, el('section', { class: 'hero' }, el('h1', {}, el('span', {}, S.home.h1), el('span', {}, S.home.h2)), el('form', { class: 'ask', onsubmit: e => { e.preventDefault(); fire(); } }, t, el('button', { class: 'btn primary', 'aria-label': S.home.go }, icon('go', 20, 2.2)))), box));
  await draw(); const off = onMe(draw); return () => { off(); };
}
