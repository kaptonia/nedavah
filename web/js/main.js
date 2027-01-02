/* 换页：地址一变，画对应的一页。每页交回一个收拾的函数。 */
import { el, put, $, icon, S, avatar, menu, closeAll, toast, empty, btn, nameOf, isPhone, LANG, store, swap, wait, seen, spoken, bones } from './util.js';
import { me, conf, load, refresh, onMe, openLogin, signOut, isAdmin } from './session.js';
import { live } from './live.js';
import { MARK } from './mark.js'; import { install, addBar, APP } from './install.js';
import './zk.js';
if (conf.sample) await import('./sample.js');
/* 同一份文件里的另一页 */
const part = async (f, k) => ({ default: (await import(f))[k] });
const routes = [
  [/^\/$/, () => import('./home.js')], [/^\/w\/([0-9a-f]{16})$/, () => import('./work.js')], [/^\/w\/([0-9a-f]{16})\/records$/, () => import('./records.js')], [/^\/w\/([0-9a-f]{16})\/note$/, () => part('./note.js', 'form')], [/^\/w\/new$/, () => import('./compose.js')], [/^\/w\/([0-9a-f]{16})\/edit$/, () => import('./compose.js')], [/^\/a\/(0x[0-9a-f]{40})(?:\/(works|projects|supporters|shop|rooms))?$/, () => import('./author.js')], [/^\/a\/(0x[0-9a-f]{40})\/support$/, () => import('./pay.js')], [/^\/a\/(0x[0-9a-f]{40})\/subscribe$/, () => import('./sub.js')], [/^\/a\/(0x[0-9a-f]{40})\/shop\/([\w.-]+)$/, () => import('./item.js')],
  [/^\/p\/([0-9a-f]{16})$/, () => import('./projects.js')], [/^\/p\/new$/, () => part('./projects.js', 'form')], [/^\/p\/([0-9a-f]{16})\/edit$/, () => part('./projects.js', 'form')], [/^\/p\/([0-9a-f]{16})\/support$/, () => part('./pay.js', 'forProject')], [/^\/p\/([0-9a-f]{16})\/subscribe$/, () => part('./sub.js', 'forProject')], [/^\/badges$/, () => import('./badges.js')], [/^\/badges\/new$/, () => part('./badges.js', 'form')], [/^\/badges\/([0-9a-f]{16})\/edit$/, () => part('./badges.js', 'form')], [/^\/badges\/([0-9a-f]{16})$/, () => part('./badges.js', 'giving')],
  ...(conf.companies ? [[/^\/c\/(0x[0-9a-f]{40})$/, () => import('./company.js')], [/^\/c\/(0x[0-9a-f]{40})\/edit$/, () => part('./company.js', 'form')], [/^\/c\/(0x[0-9a-f]{40})\/proposals$/, () => part('./company.js', 'proposals')], [/^\/c\/(0x[0-9a-f]{40})\/support$/, () => part('./pay.js', 'forCompany')], [/^\/c\/(0x[0-9a-f]{40})\/subscribe$/, () => part('./sub.js', 'forCompany')], [/^\/c\/(0x[0-9a-f]{40})\/collect$/, () => part('./collect.js', 'forCompany')], [/^\/acts\/([0-9a-f]{16})$/, () => part('./company.js', 'one')]] : []),
  [/^\/@([A-Za-z0-9_]{3,42})$/, () => import('./person.js')], [/^\/messages(?:\/([0-9a-f]{20}))?$/, () => import('./chat.js')], [/^\/join\/([0-9a-f]{20})$/, () => import('./join.js')], [/^\/notices$/, () => import('./notices.js')], [/^\/collect$/, () => import('./collect.js')], [/^\/tune$/, () => import('./tune.js')], [/^\/topic$/, () => part('./home.js', 'topic')], [/^\/me(?:\/(\w+))?$/, () => import('./me.js')],
  [/^\/become$/, () => import('./become.js')], [/^\/sell(?:\/(\w+))?$/, () => import('./sell.js')], [/^\/orders(?:\/(\d+)\/(0x[0-9a-f]{40}))?$/, () => import('./orders.js')], [/^\/about$/, () => import('./about.js')], [/^\/house$/, () => import('./house.js')], [/^\/stage$/, () => import('./stage.js')]
];
const app = $('#app'), host = el('main', { id: 'main', tabindex: '-1' }), head = el('header', { class: 'top' }), bar = el('nav', { class: 'tabbar', 'aria-label': S.nav.label }), foot = el('footer', { class: 'foot' }), abar = APP && el('header', { class: 'abar' });
app.append(el('a', { class: 'skip', href: '#main' }, S.nav.skip), conf.rehearsal ? el('p', { class: 'trial' }, S.rehearsal) : '', addBar(), APP ? abar : head, host, APP ? '' : foot, bar);
export const counts = { chat: 0, notices: 0 };
const tab = () => { const p = location.pathname; return p === '/' || p === '/tune' || p === '/topic' ? 'home' : p.startsWith('/messages') ? 'chat' : p === '/notices' ? 'bell' : p.startsWith('/me') || p === '/become' || p.startsWith('/badges') || p.startsWith('/sell') || p === '/collect' || p.startsWith('/orders') || p.startsWith('/acts') ? 'me' : ''; };
const brand = () => { const a = el('a', { class: 'brand', href: '/', 'aria-label': 'nedavah' }); a.innerHTML = MARK; return a; };
/* 换语言：键上写的是换过去的那一种 */
const tongue = () => { const [to, text, name] = LANG === 'zh' ? ['en', 'EN', 'English'] : ['zh', '中文', '中文']; return el('button', { type: 'button', class: 'tongue', lang: to, 'aria-label': name, title: name, onclick: () => { store.set('lang', to); location.reload(); } }, text); };
let drawn = '';
function chrome() {
  const t = tab(), root = location.pathname === '/', sign = JSON.stringify([t, root, counts, me.v && [me.v.address, me.v.root, me.v.name, me.v.handle, me.v.avatar, me.v.verified?.length, isAdmin()]]); if (sign === drawn) return; drawn = sign; const n = (k, href, ic, text, c) => el('a', { href, class: t === k ? 'on' : '', 'aria-current': t === k ? 'page' : null }, el('span', { class: 'ico' }, icon(ic, 22), c > 0 && el('em', {}, c > 99 ? '99+' : c)), el('span', {}, text));
  put(head, el('div', { class: 'wrap' }, brand(), !root && el('form', { class: 'seek', role: 'search', onsubmit: e => { e.preventDefault(); const v = e.target.q.value.trim(); if (v) { e.target.q.blur(); import('./home.js').then(m => m.open(v)); } } }, icon('search', 18), el('input', { name: 'q', type: 'text', placeholder: S.home.short, 'aria-label': S.home.short, autocomplete: 'off', enterkeyhint: 'go' })), el('span', { class: 'grow' }), me.v?.verified?.length ? btn([icon('plus', 17), S.post.go], () => import('./home.js').then(m => m.post()), 'sm lead' + (root ? ' here' : '')) : el('a', { class: 'btn sm lead' + (root ? ' here' : ''), href: '/become' }, S.nav.become),
    el('nav', { class: 'nav' }, n('chat', '/messages', 'chat', S.nav.chat, counts.chat), n('bell', '/notices', 'bell', S.nav.bell, counts.notices)), tongue(), me.v ? el('button', { type: 'button', class: 'mine', 'aria-label': S.nav.me, onclick: e => menu(e.currentTarget, [{ text: S.nav.me, icon: 'me', go: () => go('/me') }, me.v.root && { text: S.nav.author, icon: 'seal', go: () => go('/a/' + me.v.root) }, me.v.root && { text: S.nav.sell, icon: 'shop', go: () => go('/sell') }, isAdmin() && { text: S.nav.house, icon: 'flag', go: () => go('/house') }, '-', { text: S.nav.out, icon: 'back', go: async () => { await signOut(); go('/'); } }]) }, avatar(me.v, 34)) : btn(S.in.go, () => openLogin(), 'primary sm login')));
  put(bar, n('home', '/', 'home', S.nav.home), n('chat', '/messages', 'chat', S.nav.chat, counts.chat), n('bell', '/notices', 'bell', S.nav.bell, counts.notices), n('me', '/me', 'me', S.nav.me));
  put(foot, el('div', { class: 'wrap' }, el('span', {}, conf.sample ? S.sample : conf.rehearsal ? S.trial : 'nedavah'), el('span', { class: 'grow' }), conf.sample && el('a', { href: '/stage' }, S.stage.title), !APP && el('button', { type: 'button', class: 'linkbtn', onclick: install }, S.put2.title), el('a', { href: '/about' }, S.about.title), el('a', { href: '/about#rules' }, S.about.rules)));
}
/* 应用的顶栏：四个主屏左边写名字，点进去的页面是返回键与居中的名字。名字就是页面报上来的那一个 */
const MAIN = ['/', '/messages', '/notices', '/me']; let called = '', keyed = null; /* 一页自己的键，放在顶栏右边 */ export const barKey = (ic, name, go) => { keyed = APP && el('button', { type: 'button', class: 'iconbtn', 'aria-label': name, onclick: go }, icon(ic, 22)); };
const back = () => { if (history.state?.d > 0) return history.back(); const a = document.querySelector('.phead>a.iconbtn,.subtop>a.iconbtn'); go(a?.getAttribute('href') || { chat: '/messages', bell: '/notices', me: '/me' }[tab()] || '/', { replace: true }); };
function level() {
  if (!APP) return; const p = location.pathname, at = MAIN.includes(p); document.body.dataset.level = at ? 'main' : 'in';
  put(abar, el('div', { class: 'wrap' }, at ? [p === '/' ? el('span', { class: 'big' }, brand()) : el('b', { class: 'big' }, called), p === '/' && me.v?.verified?.length && el('button', { type: 'button', class: 'iconbtn', 'aria-label': S.post.go, onclick: () => import('./home.js').then(m => m.post()) }, icon('plus', 24))] : [el('button', { type: 'button', class: 'iconbtn aback', 'aria-label': S.back, onclick: back }, icon('back', 23)), el('b', { class: 'mid' }, called), keyed])); late();
}
/* 正文里已有同一个标题的，等它滚出去，顶栏才写 */
const late = () => { const h = APP && [...host.querySelectorAll('.page:not(.gone):not(.soon) h1')].find(x => x.checkVisibility()); abar.classList.toggle('late', !!h && h.getBoundingClientRect().bottom > 50); };
addEventListener('scroll', () => { (abar || head).classList.toggle('scrolled', scrollY > 4); if (APP) late(); }, { passive: true });
let undo = null, turn = 0, was = null; const spots = new Map(); history.scrollRestoration = 'manual'; for (const k of ['pushState', 'replaceState']) { const f = history[k].bind(history); history[k] = (s, t, u) => f(s, t, spoken(u ?? location.href)); } history.replaceState(history.state?.k ? history.state : { ...history.state, k: Math.random() }, '');
export const go = (u, { replace } = {}) => { if (spoken(u) !== location.pathname + location.search + location.hash) { spots.set(history.state?.k, scrollY); history[replace ? 'replaceState' : 'pushState']({ k: Math.random(), d: (history.state?.d || 0) + (replace ? 0 : 1) }, '', u); } else if (APP && scrollY > 4) return scrollTo({ top: 0, behavior: 'smooth' }); show(); };
/* 整个页面随地址变的几处：高亮的那一栏、会话页的版式 */
const settle = () => { const p = location.pathname; document.body.dataset.page = tab() || 'x'; document.body.classList.toggle('chatting', p.startsWith('/messages')); document.body.classList.toggle('inroom', /^\/messages\/./.test(p)); chrome(); level(); };
/* 换页：旧的留在原处，新的在后面画好再换上；到时候还没好，就先换上它的占位 */
export async function show(back) {
  const t = ++turn, path = location.pathname.replace(/\/+$/, '') || '/', r = routes.map(([re, m]) => [re.exec(path), m]).find(x => x[0]), args = r?.[0].slice(1).map(x => x && decodeURIComponent(x)); live.page(); closeAll(); $('.pop')?.remove();
  if (r && was === r[1] && undo?.move) { settle(); return undo.move(...args); }
  undo?.(); undo = null; keyed = null; was = r?.[1] || null; const from = document.body.dataset.level, way = APP && from ? MAIN.includes(path) ? from === 'in' ? 'out' : '' : back ? 'out' : 'in' : ''; const old = host.childElementCount > 0, box = el('div', { class: 'page soon' }), place = () => scrollTo(0, back && spots.has(history.state?.k) ? spots.get(history.state.k) : 0);
  const change = async () => { if (t !== turn) return box.remove(); const kids = [...host.children].filter(c => c !== box), prev = kids.find(c => !c.classList.contains('gone')); for (const c of kids) if (c !== prev) c.remove(); swap(prev, box, () => { settle(); place(); }, way); if (!box.contains(document.activeElement)) box.querySelector('[autofocus]')?.focus({ preventScroll: true }); };
  if (!r) { host.append(box); put(box, el('div', { class: 'wrap col' }, empty(S.none, el('a', { class: 'btn', href: '/' }, S.nav.home)))); title(''); return change(); }
  /* 网页上等画好再换；应用里点下去就动：先推进占位，画好一块填一块 */
  let m = null; const load = async () => { try { return await r[1](); } catch { location.reload(); return new Promise(() => { }); } }; if (APP) { called = ''; chrome(); } else { m = await load(); if (t !== turn) return; } host.append(box);
  const done = (async () => { m ||= await load(); if (t !== turn) return null; try { return await m.default(box, ...args) || null; } catch (e) { console.error(e); if (t === turn) put(box, el('div', { class: 'wrap col' }, empty(S.err.E_SERVER, btn(S.retry, () => show())))); return null; } })().then(u => { if (t === turn) undo = u; else u?.(); });
  await Promise.race([done, wait(APP && old ? 50 : old ? 450 : 250)]); if (APP && old) { if (!box.childNodes.length) put(box, el('div', { class: 'wrap col' }, bones(3))); } else if (t === turn) await seen(box); await change(); await done; if (t === turn && back) place(); if (APP && t === turn) late();
}
addEventListener('popstate', () => show(true));
document.addEventListener('click', e => { const a = e.target.closest?.('a[href]'); if (!a || e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey || a.target || a.hasAttribute('download')) return; const h = a.getAttribute('href'); if (!h.startsWith('/') || h.startsWith('//') || h.startsWith('/api/')) return; e.preventDefault(); go(h); });
export const title = t => { document.title = t ? t + ' · nedavah' : 'nedavah'; called = t || ''; if (APP && !host.querySelector('.soon')) level(); };
/* 角标：未读消息与通知 */
export const badge = { set(k, n) { if (counts[k] !== n) { counts[k] = n; chrome(); } } };
onMe(() => { counts.notices = me.v?.unread || 0; if (!me.v) counts.chat = 0; chrome(); if (me.v) import('./talks.js').then(m => m.wake()); else import('./talks.js').then(m => m.reset()); });
/* 下拉：目录也当场重读 */ if (APP) import('./pull.js').then(m => m.pull(host, async () => { await import('./home.js').then(h => h.directory(true)).catch(() => { }); await show(); }));
live.on('notice', d => { if (!d.instead) badge.set('notices', counts.notices + 1); if (d.kind === 'renamed') refresh(); }); live.on('notices-read', () => badge.set('notices', 0));
const opened = () => { const o = $('#opening'); o?.classList.add('off'); setTimeout(() => o?.remove(), 200); }; setTimeout(opened, 4000);
await load(); show().finally(opened).then(() => APP && (window.requestIdleCallback || setTimeout)(async () => { /* 空下来把各页的程序取好，头一次点进去也不用等 */ for (const [, f] of routes) await f().catch(() => { }); }));
