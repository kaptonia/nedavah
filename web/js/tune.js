/* 首页偏好：页签的次序、我的兴趣、用站上的推荐算法还是自己写的 */
import { el, put, api, icon, btn, S, why, toast, act, errLine, clearErr, seg } from './util.js';
import { me } from './session.js';
import { title } from './main.js';
import { directory, mine, first, setFirst } from './home.js';
import * as rank from './rank.js';
export default async function (page) {
  title(S.tune.title); const host = el('div', { class: 'wrap subpage slimmer' }); put(page, host);
  /* 次序：登录后记在账号里，各台设备一样 */
  const order = el('ol', { class: 'order' }), swap = act([icon('swap', 17), S.tune.swap], async () => { await setFirst(first() === 'picks' ? 'subs' : 'picks'); lay(); }, 'sm'), lay = () => put(order, [first(), first() === 'picks' ? 'subs' : 'picks'].map((k, i) => el('li', {}, el('i', {}, i + 1), S.home.tab[k]))); lay();
  /* 兴趣：一句话变规则，变成了什么摊开给人改；随手就存 */
  const r = structuredClone(rank.rule.get()), t = el('textarea', { class: 'ta', name: 'taste', rows: 3, maxlength: 300, placeholder: S.taste.hint, 'aria-label': S.home.taste }, r.text), out = el('div', { class: 'rules' }), seen = el('div', { class: 'box flat' });
  const keep = () => rank.rule.set({ ...r, text: t.value.trim() }), chips = (k, label, name = x => x) => r[k].length ? el('div', { class: 'chips' }, el('span', { class: 'k' }, label), r[k].map(x => el('button', { type: 'button', class: 'chip', 'aria-label': S.remove + ' ' + name(x), onclick: () => { r[k] = r[k].filter(y => y !== x); keep(); paint(); } }, name(x), icon('x', 13)))) : null;
  const paint = () => { put(out, chips('yes', S.taste.yes), chips('kinds', S.taste.kinds, k => S.kind[k] || k), chips('no', S.taste.no)); put(seen, el('div', { class: 'row' }, el('span', { class: 'v' }, S.taste.seen(rank.seen.all().length)), btn(S.taste.forget, () => { rank.seen.clear(); toast(S.taste.forgot); paint(); }, 'ghost sm'))); }; t.addEventListener('input', () => { Object.assign(r, rank.parse(t.value)); keep(); paint(); }); paint();
  /* 算法 */
  const code = el('textarea', { class: 'ta mono code', name: 'code', spellcheck: 'false', autocapitalize: 'none', rows: 16, placeholder: 'function rank(works, at) {\n  return works;\n}', 'aria-label': S.tune.own }, rank.own.get() || ''), err = errLine(), state = el('small', { role: 'status', class: 'cnt' }), mineBox = el('div', { class: 'ownalgo' }), source = el('a', { class: 'btn sm', href: '/js/pick.js', target: '_blank' }, S.tune.source, icon('out', 14));
  const use = act(S.tune.use, async () => { clearErr(host); put(state); if (!code.value.trim()) { code.focus(); throw { say: S.tune.empty }; } const [d, m] = await Promise.all([directory(), mine()]); let l; try { l = await rank.run(code.value, d.works, rank.facts(d, m)); } catch (e) { throw { say: S.tune.bad(e.message === 'slow' ? S.tune.slow : e.message) }; } rank.own.set(code.value); put(state, S.tune.used(new Set(l.map(x => x.id)).size)); }, 'primary sm');
  put(mineBox, code, err, el('div', { class: 'keys' }, btn(S.tune.load, async () => { try { code.value = await (await fetch('/js/pick.js')).text(); code.scrollTop = 0; } catch (e) { toast(why(e)); } }, 'sm'), source.cloneNode(true), el('span', { class: 'grow' }), state, use), el('p', { class: 'hint' }, S.tune.safe));
  const siteBox = el('div', { class: 'keys' }, source), which = k => { mineBox.hidden = k !== 'own'; siteBox.hidden = k === 'own'; if (k === 'site' && rank.own.get()) { rank.own.drop(); put(state); toast(S.tune.back); } }, now = rank.own.get() ? 'own' : 'site'; mineBox.hidden = now !== 'own'; siteBox.hidden = now === 'own';
  put(host, el('header', { class: 'subtop' }, el('a', { class: 'iconbtn', href: '/', 'aria-label': S.back }, icon('back')), el('div', {}, el('h1', {}, S.tune.title))),
    el('div', { class: 'formy tunes subcol' }, el('section', {}, el('h2', {}, S.tune.order), el('div', { class: 'orderrow' }, order, swap)), el('section', {}, el('h2', {}, S.home.taste), el('div', { class: 'stack' }, t, out, seen, el('p', { class: 'hint' }, S.taste.local))), el('section', {}, el('h2', {}, S.tune.algo), seg([['site', S.tune.site], ['own', S.tune.own]], now, which), siteBox, mineBox)));
}
