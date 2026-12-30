/* 换页：地址一变，画对应的一页。每页交回一个收拾的函数。 */
import { el, put, $, icon, S, avatar, menu, closeAll, toast, empty, btn, nameOf, isPhone, LANG, store } from './util.js';
import { me, conf, load, onMe, openLogin, signOut, isAdmin } from './session.js';
import { live } from './live.js';
import { MARK } from './mark.js';
if (conf.sample) await import('./sample.js');
/* 同一份文件里的另一页 */
const part = async (f, k) => ({ default: (await import(f))[k] });
const routes = [
  [/^\/$/, () => import('./home.js')], [/^\/w\/([0-9a-f]{16})$/, () => import('./work.js')], [/^\/w\/([0-9a-f]{16})\/records$/, () => import('./records.js')], [/^\/w\/([0-9a-f]{16})\/note$/, () => part('./note.js', 'form')], [/^\/a\/(0x[0-9a-f]{40})(?:\/(works|projects|supporters|shop|rooms))?$/, () => import('./author.js')], [/^\/a\/(0x[0-9a-f]{40})\/support$/, () => import('./pay.js')], [/^\/a\/(0x[0-9a-f]{40})\/subscribe$/, () => import('./sub.js')], [/^\/a\/(0x[0-9a-f]{40})\/shop\/([\w.-]+)$/, () => import('./item.js')],
  [/^\/p\/([0-9a-f]{16})$/, () => import('./projects.js')], [/^\/p\/new$/, () => part('./projects.js', 'form')], [/^\/p\/([0-9a-f]{16})\/edit$/, () => part('./projects.js', 'form')], [/^\/p\/([0-9a-f]{16})\/support$/, () => part('./pay.js', 'forProject')], [/^\/p\/([0-9a-f]{16})\/subscribe$/, () => part('./sub.js', 'forProject')], [/^\/badges$/, () => import('./badges.js')], [/^\/badges\/new$/, () => part('./badges.js', 'form')], [/^\/badges\/([0-9a-f]{16})\/edit$/, () => part('./badges.js', 'form')], [/^\/badges\/([0-9a-f]{16})$/, () => part('./badges.js', 'giving')],
  ...(conf.companies ? [[/^\/c\/(0x[0-9a-f]{40})$/, () => import('./company.js')], [/^\/c\/(0x[0-9a-f]{40})\/edit$/, () => part('./company.js', 'form')], [/^\/c\/(0x[0-9a-f]{40})\/proposals$/, () => part('./company.js', 'proposals')], [/^\/c\/(0x[0-9a-f]{40})\/support$/, () => part('./pay.js', 'forCompany')], [/^\/c\/(0x[0-9a-f]{40})\/subscribe$/, () => part('./sub.js', 'forCompany')], [/^\/c\/(0x[0-9a-f]{40})\/collect$/, () => part('./collect.js', 'forCompany')], [/^\/acts\/([0-9a-f]{16})$/, () => part('./company.js', 'one')]] : []),
  [/^\/@([A-Za-z0-9_]{3,42})$/, () => import('./person.js')], [/^\/messages(?:\/([0-9a-f]{20}))?$/, () => import('./chat.js')], [/^\/join\/([0-9a-f]{20})$/, () => import('./join.js')], [/^\/notices$/, () => import('./notices.js')], [/^\/collect$/, () => import('./collect.js')], [/^\/tune$/, () => import('./tune.js')], [/^\/topic$/, () => part('./home.js', 'topic')], [/^\/me(?:\/(\w+))?$/, () => import('./me.js')],
  [/^\/become$/, () => import('./become.js')], [/^\/sell(?:\/(\w+))?$/, () => import('./sell.js')], [/^\/orders(?:\/(\d+)\/(0x[0-9a-f]{40}))?$/, () => import('./orders.js')], [/^\/about$/, () => import('./about.js')], [/^\/house$/, () => import('./house.js')], [/^\/stage$/, () => import('./stage.js')]
];
const app = $('#app'), host = el('main', { id: 'main', tabindex: '-1' }), head = el('header', { class: 'top' }), bar = el('nav', { class: 'tabbar', 'aria-label': S.nav.label }), foot = el('footer', { class: 'foot' });
app.append(el('a', { class: 'skip', href: '#main' }, S.nav.skip), head, host, foot, bar);
export const counts = { chat: 0, notices: 0 };
const tab = () => { const p = location.pathname; return p === '/' || p === '/tune' || p === '/topic' ? 'home' : p.startsWith('/messages') ? 'chat' : p === '/notices' ? 'bell' : p.startsWith('/me') || p === '/become' || p.startsWith('/badges') || p.startsWith('/sell') || p === '/collect' || p.startsWith('/orders') || p.startsWith('/acts') ? 'me' : ''; };
const brand = () => { const a = el('a', { class: 'brand', href: '/', 'aria-label': 'nedavah' }); a.innerHTML = MARK; return a; };
/* 换语言：键上写的是换过去的那一种 */
const tongue = () => { const [to, text, name] = LANG === 'zh' ? ['en', 'EN', 'English'] : ['zh', '中文', '中文']; return el('button', { type: 'button', class: 'tongue', lang: to, 'aria-label': name, title: name, onclick: () => { store.set('lang', to); location.reload(); } }, text); };
function chrome() {
  const t = tab(), root = location.pathname === '/', n = (k, href, ic, text, c) => el('a', { href, class: t === k ? 'on' : '', 'aria-current': t === k ? 'page' : null }, el('span', { class: 'ico' }, icon(ic, 22), c > 0 && el('em', {}, c > 99 ? '99+' : c)), el('span', {}, text));
  put(head, el('div', { class: 'wrap' }, brand(), !root && el('form', { class: 'seek', role: 'search', onsubmit: e => { e.preventDefault(); const v = e.target.q.value.trim(); if (v) { e.target.q.blur(); import('./home.js').then(m => m.open(v)); } } }, icon('search', 18), el('input', { name: 'q', type: 'text', placeholder: S.home.short, 'aria-label': S.home.short, autocomplete: 'off', enterkeyhint: 'go' })), el('span', { class: 'grow' }), me.v?.verified?.length ? btn([icon('plus', 17), S.post.go], () => import('./home.js').then(m => m.post()), 'sm lead' + (root ? ' here' : '')) : el('a', { class: 'btn sm lead' + (root ? ' here' : ''), href: '/become' }, S.nav.become),
    el('nav', { class: 'nav' }, n('chat', '/messages', 'chat', S.nav.chat, counts.chat), n('bell', '/notices', 'bell', S.nav.bell, counts.notices)), tongue(), me.v ? el('button', { type: 'button', class: 'mine', 'aria-label': S.nav.me, onclick: e => menu(e.currentTarget, [{ text: S.nav.me, icon: 'me', go: () => go('/me') }, me.v.root && { text: S.nav.author, icon: 'seal', go: () => go('/a/' + me.v.root) }, me.v.root && { text: S.nav.sell, icon: 'shop', go: () => go('/sell') }, isAdmin() && { text: S.nav.house, icon: 'flag', go: () => go('/house') }, '-', { text: S.nav.out, icon: 'back', go: async () => { await signOut(); go('/'); } }]) }, avatar(me.v, 34)) : btn(S.in.go, () => openLogin(), 'primary sm login')));
  put(bar, n('home', '/', 'home', S.nav.home), n('chat', '/messages', 'chat', S.nav.chat, counts.chat), n('bell', '/notices', 'bell', S.nav.bell, counts.notices), n('me', '/me', 'me', S.nav.me));
  put(foot, el('div', { class: 'wrap' }, el('span', {}, conf.sample ? S.sample : 'nedavah'), el('span', { class: 'grow' }), conf.sample && el('a', { href: '/stage' }, S.stage.title), el('a', { href: '/about' }, S.about.title), el('a', { href: '/about#rules' }, S.about.rules)));
}
addEventListener('scroll', () => head.classList.toggle('scrolled', scrollY > 4), { passive: true });
let undo = null, turn = 0; const spots = new Map(); history.scrollRestoration = 'manual'; if (!history.state?.k) history.replaceState({ ...history.state, k: Math.random() }, '');
export const go = (u, { replace } = {}) => { if (u !== location.pathname + location.search + location.hash) { spots.set(history.state?.k, scrollY); history[replace ? 'replaceState' : 'pushState']({ k: Math.random() }, '', u); } show(); };
export async function show(back) {
  const t = ++turn, path = location.pathname.replace(/\/+$/, '') || '/', r = routes.map(([re, m]) => [re.exec(path), m]).find(x => x[0]); live.page(); closeAll(); $('.pop')?.remove(); undo?.(); undo = null; chrome(); document.body.dataset.page = tab() || 'x';
  if (!r) { put(host, el('div', { class: 'wrap col' }, empty(S.none, el('a', { class: 'btn', href: '/' }, S.nav.home)))); return; }
  const m = await r[1](); if (t !== turn) return; const box = el('div', { class: 'page' }); put(host, box); if (!back) scrollTo(0, 0);
  try { undo = await m.default(box, ...r[0].slice(1).map(x => x && decodeURIComponent(x))) || null; } catch (e) { console.error(e); if (t === turn) put(box, el('div', { class: 'wrap col' }, empty(S.err.E_SERVER, btn(S.retry, () => show())))); }
  if (t !== turn) { undo?.(); return; } if (back && spots.has(history.state?.k)) scrollTo(0, spots.get(history.state?.k));
}
addEventListener('popstate', () => show(true));
document.addEventListener('click', e => { const a = e.target.closest?.('a[href]'); if (!a || e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey || a.target || a.hasAttribute('download')) return; const h = a.getAttribute('href'); if (!h.startsWith('/') || h.startsWith('//') || h.startsWith('/api/')) return; e.preventDefault(); go(h); });
export const title = t => { document.title = t ? t + ' · nedavah' : 'nedavah'; };
/* 角标：未读消息与通知 */
export const badge = { set(k, n) { if (counts[k] !== n) { counts[k] = n; chrome(); } } };
onMe(() => { counts.notices = me.v?.unread || 0; if (!me.v) counts.chat = 0; chrome(); if (me.v) import('./talks.js').then(m => m.wake()); else import('./talks.js').then(m => m.reset()); });
live.on('notice', d => { if (!d.instead) badge.set('notices', counts.notices + 1); }); live.on('notices-read', () => badge.set('notices', 0));
await load(); show();
