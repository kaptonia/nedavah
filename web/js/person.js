import { el, put, api, icon, btn, S, why, toast, empty, bones, avatar, tick, wears, menu, nameOf, confirm } from './util.js';
import { me, needLogin, needHandle, onMe } from './session.js';
import { title, go } from './main.js';
import { report } from './report.js';
import { face } from './util.js';
import { standing } from './backers.js';
import { pcover } from './projects.js';
export default async function (page, h) {
  const host = el('div', { class: 'wrap col' }); put(page, host); put(host, bones(2));
  const draw = async () => {
    let p, l; try { [p, l] = await Promise.all([api('/people/' + h), me.v ? api('/me/lists') : { follows: [] }]); } catch (e) { return put(host, empty(e.status === 404 ? S.person.none : why(e), e.status !== 404 && btn(S.retry, draw))); }
    title(nameOf(p)); const mine = me.v?.address === p.address, t = p.root || p.address, on = l.follows.includes(t);
    put(host, el('section', { class: 'ahead' }, avatar(p, 84), el('div', {}, el('h1', {}, el('bdi', {}, nameOf(p)), tick(p.verified?.length), wears(p)), el('p', { class: 'sub' }, p.handle && el('span', {}, '@' + p.handle), el('span', {}, S.author.followers(p.followers))), p.bio && el('p', { class: 'bio' }, p.bio), p.root ? el('a', { class: 'chip', href: '/a/' + p.root }, icon('seal', 15), S.person.author) : null), !mine && el('button', { type: 'button', class: 'iconbtn', 'aria-label': S.more, onclick: e => menu(e.currentTarget, [{ text: p.blocked ? S.person.unblock : S.person.block, icon: 'x', danger: !p.blocked, go: () => needLogin(async () => { if (!p.blocked && !await confirm({ title: S.person.block, text: S.person.blockSay, yes: S.person.block, danger: 1 })) return; try { await api('/me/blocks/' + p.address, { method: p.blocked ? 'DELETE' : 'PUT' }); draw(); } catch (e) { toast(why(e)); } }) }, { text: S.report, icon: 'flag', danger: 1, go: () => report('account', p.address) }]) }, icon('more'))),
      mine ? el('div', { class: 'keys' }, el('a', { class: 'btn sm', href: '/me/profile' }, icon('edit', 16), S.person.edit)) : el('div', { class: 'keys' }, btn(on ? S.author.following : S.author.follow, () => needLogin(async () => { try { await api('/me/follows/' + t, { method: on ? 'DELETE' : 'PUT' }); draw(); } catch (e) { toast(why(e)); } }), on ? 'on' : 'primary'), p.mayWrite ? btn([icon('chat', 18), S.author.write], () => needHandle(() => import('./talks.js').then(m => m.write(p.address)))) : el('span', { class: 'hint' }, S.person.closed)),
      p.badges?.length ? el('section', { class: 'sec' }, el('h2', {}, S.badge.one), el('div', { class: 'bgrid' }, p.badges.map(b => el('a', { href: '/a/' + b.root }, face(b, 40), el('span', {}, el('b', {}, b.name), el('small', {}, b.author || S.someone)))))) : null,
      p.supports?.length ? el('section', { class: 'sec' }, el('h2', {}, S.person.supports), standing(p.supports, pcover)) : null);
  };
  await draw(); return onMe(draw);
}
