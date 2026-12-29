/* 项目：作者把自己的几件作品归在一处，写明这笔钱用来做什么。项目的款项与给作者本人的分开记。 */
import { el, put, api, icon, btn, S, why, toast, empty, bones, act, errLine, clearErr, field, avatar, tick, wears, menu, confirm, usdc, short, day, nowS } from './util.js';
import { me, onMe } from './session.js';
import { live } from './live.js';
import { title, go } from './main.js';
import { row, cover } from './home.js';
import { crowd } from './backers.js';
import { supportProject, keys } from './pay.js';
import { owing } from './collect.js';
import { subscribeProject, canSubscribe, priceInput, priceBox, priceIn } from './sub.js';
import { report } from './report.js';
import { chainOf, txLink } from './wallet.js';
export const pcover = p => { const c = el('span', { class: 'cover', 'aria-hidden': 'true' }, icon('folder', 28, 1.4)); if (p.cover) { const i = el('img', { src: p.cover, alt: '', loading: 'lazy', referrerpolicy: 'no-referrer' }); i.addEventListener('error', () => i.remove()); c.append(i); } return c; };
export const projectRow = p => el('article', { class: 'item' }, el('a', { class: 'hit', href: '/p/' + p.id }, pcover(p), el('span', { class: 'txt' }, el('b', {}, p.title), p.about && el('span', { class: 'line1' }, p.about.split('\n')[0]), el('span', { class: 'meta' }, el('span', {}, S.proj.count(p.count)), !p.open && el('span', { class: 'tag' }, S.proj.done)))));
/* 作品页上的一行：属于哪个项目 */
export const inProject = l => l.length ? el('div', { class: 'inproj' }, l.map(p => el('a', { href: '/p/' + p.id }, pcover(p), el('span', {}, el('small', {}, S.proj.of), el('b', {}, p.title)), icon('go', 17)))) : null;
export function tab(body, a) {
  put(body, a.mine && a.verified && el('div', { class: 'keys' }, el('a', { class: 'btn sm', href: '/p/new' }, icon('plus', 17), S.proj.make)), a.projects.length ? el('div', { class: 'list' }, a.projects.map(projectRow)) : empty(a.mine ? S.proj.none : S.proj.none2));
}
/* ---------- 项目页 */
export default async function (page, id) {
  let p, off = []; const over = el('div', { class: 'parts' }), side = el('aside', { class: 'side' }); put(page, el('div', { class: 'wrap two' }, el('div', { class: 'mainc' }, over), side)); put(over, bones(2));
  const draw = async () => { try { p = await api('/projects/' + id); } catch (e) { put(side); return put(over, empty(e.status === 404 ? S.proj.gone : why(e), e.status !== 404 && btn(S.retry, draw))); } paint(); };
  const turn = async open => { if (!open && !await confirm({ title: S.proj.finish, text: S.proj.finishSay, yes: S.proj.finish })) return; try { await api(`/projects/${id}/open`, { method: 'PUT', body: { open } }); draw(); } catch (e) { toast(why(e)); } };
  const off2 = async () => { if (await confirm({ title: S.work.withdraw, text: S.proj.withdrawSay, yes: S.work.withdraw, danger: 1 })) try { await api('/projects/' + id, { method: 'DELETE' }); go(`/a/${p.root}/projects`); } catch (e) { toast(why(e)); } };
  const paint = () => {
    if (p.hidden) { put(side); return put(over, empty(p.hidden === 'unverified' ? S.work.lapsed : S.work.hidden(S.rule[p.hidden]))); } const a = p.author; title(p.title);
    put(over, el('section', { class: 'whead' }, p.cover && el('div', { class: 'big wide' }, pcover(p)), el('div', { class: 'ptop' }, el('h1', {}, p.title), !p.open && el('span', { class: 'tag' }, S.proj.done), el('span', { class: 'grow' }), p.mine && el('a', { class: 'btn sm', href: `/p/${id}/edit` }, S.edit), el('button', { type: 'button', class: 'iconbtn', 'aria-label': S.more, onclick: e => menu(e.currentTarget, [{ text: S.share, icon: 'link', go: () => navigator.clipboard.writeText(location.href).then(() => toast(S.copied)) }, p.mine && { text: p.open ? S.proj.finish : S.proj.reopen, icon: p.open ? 'check' : 'refresh', go: () => turn(!p.open) }, p.mine && { text: S.work.withdraw, icon: 'trash', danger: 1, go: off2 }, !p.mine && { text: S.report, icon: 'flag', danger: 1, go: () => report('project', id) }]) }, icon('more'))), p.about && el('p', { class: 'ptext' }, p.about)),
      p.purpose && el('section', { class: 'purpose' }, el('h2', {}, S.proj.purpose), el('p', { class: 'ptext' }, p.purpose)),
      p.works.length ? el('section', { class: 'sec' }, el('h2', {}, S.author.works), el('div', { class: 'list' }, p.works.map(w => row(w)))) : null,
      el('section', { class: 'sec' }, el('h2', {}, S.author.supporters), crowd(p.supporters, S.author.noNames)));
    const pay = p.mine && a.payout ? null : !p.open ? el('p', { class: 'note' }, S.proj.closed) : !a.payout ? el('p', { class: 'note' }, S.pay.noAddress) : [keys(p.price, () => supportProject(id), () => subscribeProject(id)), el('p', { class: 'hint' }, S.proj.goes(a.name || short(a.root)))];
    put(side, el('section', { class: 'panel plain author' }, pay, el('a', { class: 'person byline', href: '/a/' + a.root }, avatar(a, 40), el('div', {}, el('b', {}, el('bdi', {}, a.name || short(a.root)), tick(true), wears(a)), el('small', {}, S.proj.by)))), p.money && money(p.money), p.mine && !p.open && canSubscribe() && still());
  };
  await draw(); let t, topic; if (p?.root) { topic = live.topic('author:' + p.root); off.push(topic, live.on('author', d => { if (d.root === p.root) { clearTimeout(t); t = setTimeout(draw, 200); } })); } off.push(live.on('again', draw), onMe(draw)); return () => { clearTimeout(t); off.forEach(f => f()); };
}
/* 项目完成了，合约里的订阅还在：请作者去结束 */
function still() { const e = el('div', { class: 'panel', hidden: true }); owing().then(v => { const n = v.chains.reduce((n, c) => n + c.still.length, 0); if (!n) return; e.hidden = false; put(e, el('p', { class: 'hint' }, S.take.still(n)), el('a', { class: 'btn sm', href: '/collect' }, S.take.endStill)); }).catch(() => { }); return e; }
/* 收到的款项：只给作者自己看 */
function money(m) {
  const line = x => { const c = chainOf(x.chain), l = c && txLink(c, x.tx), k = [el('span', {}, el('b', {}, x.name || el('span', { class: 'mono' }, short(x.payer))), el('small', {}, day(x.at), x.monthly && ' · ' + S.sub.key)), el('strong', {}, usdc(x.value))]; return el('li', {}, l ? el('a', { href: l, target: '_blank', rel: 'noopener noreferrer' }, k) : el('div', {}, k)); };
  return el('section', { class: 'panel money' }, el('h3', {}, S.proj.money), el('p', { class: 'sum' }, usdc(m.sum), el('small', {}, 'USDC')), el('p', { class: 'hint' }, S.proj.moneySay(m.count)), m.list.length ? el('ul', {}, m.list.map(line)) : null);
}
/* ---------- 开项目与修改 */
export async function form(page, id) {
  const host = el('div', { class: 'wrap subpage' }); put(page, host); put(host, bones(3)); if (!me.v?.root) return put(host, empty(S.err.E_NOT_AUTHOR, el('a', { class: 'btn', href: '/become' }, S.nav.become)));
  let a, p = { title: '', about: '', purpose: '', works: [], own: null }; try { [a, p] = await Promise.all([api('/authors/' + me.v.root), id ? api('/projects/' + id) : p]); } catch (e) { return put(host, empty(e.status === 404 ? S.proj.gone : why(e))); } if (id && !p.mine) return put(host, empty(S.err.E_FORBIDDEN)); title(id ? S.proj.edit : S.proj.make);
  const home = id ? '/p/' + id : `/a/${me.v.root}/projects`, on = new Set(p.works.map(w => w.id)); let own = p.own;
  const t = el('input', { class: 'inp', name: 'title', maxlength: 40, value: p.title, placeholder: S.proj.titleHint, oninput: () => look() }), b = el('textarea', { class: 'ta', name: 'about', rows: 4, maxlength: 1000, placeholder: S.proj.aboutHint }, p.about), u = el('textarea', { class: 'ta', name: 'purpose', rows: 3, maxlength: 300, placeholder: S.proj.purposeHint }, p.purpose);
  const cost = priceInput(p.price), n = el('span', { class: 'cnt' }), face = el('div', { class: 'pface' }), name = el('h3'), f = el('input', { type: 'file', accept: 'image/*', hidden: true });
  const look = () => { const first = a.works.find(w => on.has(w.id) && w.thumb); put(face, pcover({ cover: own ? `/avatars/${own}.jpg` : first?.thumb })); put(name, t.value.trim() || S.proj.untitled); put(n, on.size ? S.proj.picked(on.size) : ''); put(drop, own && btn(S.proj.autoCover, () => { own = null; look(); }, 'ghost sm')); }, drop = el('span');
  f.addEventListener('change', async () => { if (!f.files[0]) return; try { own = (await api('/projects/cover', { method: 'POST', raw: true, body: f.files[0] })).sha; look(); } catch (e) { toast(e.code === 'E_FORM' ? S.me.badImage : why(e)); } f.value = ''; });
  const pick = w => el('button', { type: 'button', class: 'choose', role: 'checkbox', 'aria-checked': String(on.has(w.id)), onclick: e => { on.has(w.id) ? on.delete(w.id) : on.add(w.id); e.currentTarget.setAttribute('aria-checked', String(on.has(w.id))); look(); } }, cover(w), el('b', {}, w.title), el('i', { class: 'boxy' }, icon('check', 14, 3)));
  put(host, el('header', { class: 'subtop' }, el('a', { class: 'iconbtn', href: home, 'aria-label': S.back }, icon('back')), el('div', {}, el('h1', {}, id ? S.proj.edit : S.proj.make), el('p', { class: 'hint' }, S.proj.lede))),
    el('div', { class: 'subgrid' }, el('div', { class: 'subpick formy' }, el('section', {}, el('h2', {}, S.proj.title), t), el('section', {}, el('h2', {}, S.proj.about), b), el('section', {}, el('h2', {}, S.proj.purpose), u), canSubscribe() && el('section', {}, el('h2', {}, S.sub.priceOf), priceBox(cost), el('p', { class: 'hint' }, S.sub.priceNote)), el('section', {}, el('h2', {}, S.author.works, n), a.works.length ? el('div', { class: 'chooser' }, a.works.map(pick)) : el('p', { class: 'hint' }, S.proj.noWorks))),
      el('aside', { class: 'subcard' }, face, name, el('div', { class: 'keys mid' }, btn(S.proj.cover, () => f.click(), 'sm'), drop, f), errLine(), act(id ? S.save : S.proj.make, async () => { clearErr(host); if (!t.value.trim()) { t.focus(); throw { say: S.proj.needTitle }; } const price = priceIn(cost); const r = await api('/projects' + (id ? '/' + id : ''), { method: id ? 'PUT' : 'POST', body: { title: t.value, about: b.value, purpose: u.value, cover: own, price, works: a.works.filter(w => on.has(w.id)).map(w => w.id) } }); go('/p/' + r.id); }, 'primary lg full'))));
  look(); if (!id) t.focus();
}
