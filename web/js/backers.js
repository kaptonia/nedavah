/* 支持者：一人一行，订阅者在前。不显示金额，也不按多少排。
   右边一串珠子，一珠是一个月，从第一次支持的那个月串到现在，至多十二颗：实心是单次支持，连成线的是订阅。 */
import { el, api, icon, S, avatar, tick, wears, nameOf, linkOf, confirm, toast, why, nowS } from './util.js';
const NS = 'http://www.w3.org/2000/svg', svg = (t, a, ...k) => { const e = document.createElementNS(NS, t); for (const [n, v] of Object.entries(a)) e.setAttribute(n, v); e.append(...k); return e; };
const ymOf = t => { const d = new Date(t * 1000); return d.getUTCFullYear() * 12 + d.getUTCMonth(); }, ymText = m => `${Math.floor(m / 12)}-${String(m % 12 + 1).padStart(2, '0')}`;
export function beads(x) {
  if (!x.months.length) return null; const now = ymOf(nowS()), from = Math.max(x.months[0][0], now - 11), at = new Map(x.months.map(m => [m[0], m])), n = now - from + 1, G = 13, W = (n - 1) * G + 10, kids = [];
  for (let i = 0; i < n; i++) { const m = at.get(from + i), [, once, sub] = m || [0, 0, false], cx = 5 + i * G; if (i && sub && at.get(from + i - 1)?.[2]) kids.unshift(svg('path', { d: `M${cx - G} 5H${cx}`, class: 'str' })); const c = svg('circle', { cx, cy: 5, r: !m ? 1.2 : once ? 3.6 : 3, class: !m ? 'no' : once ? 'one' : 'sub' }), t = svg('title', {}); t.textContent = [ymText(from + i), sub && S.back.sub, once && S.back.times(once)].filter(Boolean).join('，'); c.append(t); kids.push(c); }
  return svg('svg', { class: 'beads', width: W, height: 10, viewBox: `0 0 ${W} 10`, role: 'img', 'aria-label': S.back.beads(x.months.length) }, ...kids);
}
/* 一句话：订阅自哪月，单次几回 */
export const said = (x, only) => [x.since ? S.back.since(ymText(ymOf(x.since))) : x.was && S.back.was, x.times ? only ? S.back.n(x.times) : S.back.times(x.times) : null, !x.settled && S.pay.settling].filter(Boolean).join(' · ');
const off = x => el('button', { type: 'button', class: 'iconbtn sm', 'aria-label': S.pay.unname, title: S.pay.unname, onclick: async () => { if (!await confirm({ title: S.pay.unname, text: S.pay.unnameSay, yes: S.pay.unname })) return; try { for (const id of x.mine) await api('/supports/' + id, { method: 'DELETE' }); toast(S.done2); } catch (e) { toast(why(e)); } } }, icon('x', 15));
const person = (x, size) => el('li', {}, x.by ? el('a', { href: linkOf(x.by), tabindex: '-1' }, avatar(x.by, size)) : avatar({ name: x.name }, size), el('div', {}, el('p', { class: 'nm' }, x.by ? el('a', { href: linkOf(x.by) }, el('bdi', {}, x.name)) : el('bdi', {}, x.name), x.by?.verified?.length ? tick(true) : null, wears(x.by), x.quiet && el('span', { class: 'tag' }, S.pay.quietTag)), el('small', {}, said(x, !x.since)), x.words && el('p', { class: 'wd' }, x.words)), beads(x), x.mine.length ? off(x) : null);
/* 作者页与项目页共用 */
export function crowd(l, none) {
  if (!l.length) return el('p', { class: 'quietline' }, none); const subs = l.filter(x => x.since), once = l.filter(x => !x.since), part = (t, k, size, c) => k.length ? el('section', {}, el('h3', {}, t, el('span', {}, k.length)), el('ul', { class: c }, k.map(x => person(x, size)))) : null;
  return el('div', { class: 'crowd' }, part(S.back.subs, subs, 44, 'subsl'), part(S.back.once, once, 34, 'oncel'));
}
/* 个人主页：他支持了谁，支持了哪些项目 */
export function standing(l, cover) {
  const row = x => el('li', {}, x.project ? el('a', { class: 'pthumb', href: '/p/' + x.project.id, tabindex: '-1' }, cover(x.project)) : el('a', { href: '/a/' + x.root, tabindex: '-1' }, avatar({ ...x.author, name: x.name }, 44)), el('div', {}, el('p', { class: 'nm' }, x.project ? el('a', { href: '/p/' + x.project.id }, x.project.title) : el('a', { href: '/a/' + x.root }, el('bdi', {}, x.name || S.someone)), !x.project && x.author?.verified ? tick(true) : null, x.quiet && el('span', { class: 'tag' }, S.pay.quietTag)), el('small', {}, said(x), x.project && [' · ', x.name || S.someone])), beads(x));
  const part = (t, k) => k.length ? el('section', {}, el('h3', {}, t, el('span', {}, k.length)), el('ul', { class: 'subsl' }, k.map(row))) : null; return el('div', { class: 'crowd' }, part(S.back.authors, l.filter(x => !x.project)), part(S.back.projects, l.filter(x => x.project)));
}
