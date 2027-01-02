/* 支持者：一人一行，订阅者在前。每次写明金额，不按多少排，也不算合计。右边写订阅了几个月，或单次支持了几次。 */
import { el, api, icon, S, avatar, tick, wears, linkOf, confirm, toast, why, day, usdc } from './util.js';
const ymText = t => { const d = new Date(t * 1000); return `${d.getUTCFullYear()}-${String(d.getUTCMonth() + 1).padStart(2, '0')}`; };
/* 订阅过的写几个月，只单次支持过的写几次 */
const count = x => { const [n, unit] = x.months ? [x.months, S.backs.month(x.months)] : [x.since ? 0 : x.times, S.backs.time(x.times)]; return n ? [el('b', {}, n), ' ', unit] : null; }, tally = x => { const c = count(x); return c && el('p', { class: 'tally' }, c); };
/* 不止一次的，点开看每一次和当次的附言。页面自己重画时，点开的还开着 */
const opened = new Set(), sumOf = e => e.monthly ? S.sub.per(usdc(e.value)) : usdc(e.value) + ' USDC', entry = e => el('li', {}, el('span', {}, e.monthly ? S.backs.since(ymText(e.at)) : day(e.at), ' · ', el('b', {}, sumOf(e)), e.quiet && el('span', { class: 'tag' }, S.pay.quietTag)), e.words && el('p', {}, e.words), e.id && off({ mine: [e.id] }));
function unfold(x) {
  const k = x.by?.address || x.name, list = el('ul', { class: 'each' }, x.each.map(entry)), key = el('button', { type: 'button', class: 'tally', 'aria-label': S.backs.each, onclick: () => { opened.has(k) ? opened.delete(k) : opened.add(k); show(); } }, count(x) || S.backs.each, icon('down', 15)), show = () => { list.hidden = !opened.has(k); key.setAttribute('aria-expanded', String(opened.has(k))); }; show(); return { list, key };
}
/* 一句话：订阅自哪月。单次几回只在右边写的是月数时才写在这里 */
export const said = (x, only) => [x.since ? S.backs.since(ymText(x.since)) : x.was && S.backs.was, x.times ? x.months || x.since ? S.backs.times(x.times) : !only && S.backs.gave : null, !x.settled && S.pay.settling].filter(Boolean).join(' · ');
const off = x => el('button', { type: 'button', class: 'iconbtn sm', 'aria-label': S.pay.unname, title: S.pay.unname, onclick: async () => { if (!await confirm({ title: S.pay.unname, text: S.pay.unnameSay, yes: S.pay.unname })) return; try { for (const id of x.mine) await api('/supports/' + id, { method: 'DELETE' }); toast(S.done2); } catch (e) { toast(why(e)); } } }, icon('x', 15));
const person = (x, size) => { const u = x.each.length > 1 && unfold(x), sub = x.each.find(e => e.active), one = !u && x.each[0], about = [one && !one.monthly ? day(one.at) : said(x, true) || S.backs.latest(day(x.each[0].at)), sumOf(sub || one || x.each[0]), one && !one.monthly && !x.settled && S.pay.settling].filter(Boolean).join(' · '); return el('li', { class: u ? 'more' : '' }, x.by ? el('a', { href: linkOf(x.by), tabindex: '-1' }, avatar(x.by, size)) : avatar({ name: x.name }, size), el('div', {}, el('p', { class: 'nm' }, x.by ? el('a', { href: linkOf(x.by) }, el('bdi', {}, x.name)) : el('bdi', {}, x.name), x.by?.verified?.length ? tick(true) : null, wears(x.by), x.quiet && el('span', { class: 'tag' }, S.pay.quietTag)), about && el('small', {}, about), x.words && el('p', { class: 'wd' }, x.words), u?.list), u ? u.key : tally(x), !u && x.mine.length ? off(x) : null); };
/* 作者页与项目页共用 */
export function crowd(l, none) {
  if (!l.length) return el('p', { class: 'quietline' }, none); const subs = l.filter(x => x.since), once = l.filter(x => !x.since), part = (t, k, size, c) => k.length ? el('section', {}, el('h3', {}, t, el('span', {}, k.length)), el('ul', { class: c }, k.map(x => person(x, size)))) : null;
  return el('div', { class: 'crowd' }, part(S.backs.subs, subs, 44, 'subsl'), part(S.backs.once, once, 34, 'oncel'));
}
/* 个人主页：他支持了谁，支持了哪些项目 */
const homeOf = x => (x.author?.company ? '/c/' : '/a/') + x.root;
export function standing(l, cover) {
  const row = x => el('li', {}, x.project ? el('a', { class: 'pthumb', href: '/p/' + x.project.id, tabindex: '-1' }, cover(x.project)) : el('a', { href: homeOf(x), tabindex: '-1' }, avatar({ ...x.author, name: x.name }, 44)), el('div', {}, el('p', { class: 'nm' }, x.project ? el('a', { href: '/p/' + x.project.id }, x.project.title) : el('a', { href: homeOf(x) }, el('bdi', {}, x.name || S.someone)), !x.project && x.author?.verified ? tick(true) : null, x.quiet && el('span', { class: 'tag' }, S.pay.quietTag)), el('small', {}, said(x), x.project && [' · ', x.name || S.someone])), tally(x));
  const part = (t, k) => k.length ? el('section', {}, el('h3', {}, t, el('span', {}, k.length)), el('ul', { class: 'subsl' }, k.map(row))) : null; return el('div', { class: 'crowd' }, part(S.backs.authors, l.filter(x => !x.project)), part(S.backs.projects, l.filter(x => x.project)));
}
