/* 支持页与订阅页共用的部分：页头、选金额、钱包一行、结果。 */
import { el, put, api, icon, btn, S, why, store, usdc, grouped, copyKey, avatar, empty, short, bones } from './util.js';
import { title } from './main.js';
import * as W from './wallet.js';
export const NO = { moved: () => S.author.moved, unverified: () => S.pay.unverified, 'no-address': () => S.pay.noAddress, enough: () => S.pay.enough + S.pay.enoughSub, closed: () => S.proj.closed, over: () => S.co.over };
export const line = (k, v, c) => el('div', { class: c }, el('dt', {}, k), el('dd', {}, v));
export const part = (t, ...k) => el('section', {}, el('h2', {}, t), k);
/* 打开一页：读作者与收款地址，读不到或不能付就说明原因。返回空即已经说完了 */
export async function open(page, root, heading, lede, project, firm) {
  const work = new URLSearchParams(location.search).get('work'), host = el('div', { class: 'wrap subpage' }), get = () => api(`/authors/${root}/pay` + (project ? '?project=' + project.id : work ? '?work=' + encodeURIComponent(work) : '')), home = project ? '/p/' + project.id : work ? '/w/' + work : (firm ? '/c/' : '/a/') + root; put(page, host); put(host, bones(3)); let a, p;
  try { [a, p] = await Promise.all([api((firm ? '/companies/' : '/authors/') + root), get()]); } catch (e) { put(host, empty(e.status === 404 ? firm ? S.err.E_NO_COMPANY : S.author.none : why(e), el('a', { class: 'btn', href: '/' }, S.nav.home))); return; }
  const name = a.name || short(root), toHome = c => el('a', { class: 'btn' + (c ? ' ' + c : ''), href: home }, project ? S.proj.back : work ? S.pay.toWork : firm ? S.co.back : S.pay.toAuthor); title(heading(name));
  const top = el('header', { class: 'subtop' }, el('a', { class: 'iconbtn', href: home, 'aria-label': S.back }, icon('back')), avatar(a, 52), el('div', {}, el('h1', {}, heading(name)), el('p', { class: 'hint' }, lede)));
  const stop = (t, ...k) => put(host, top, el('div', { class: 'subend' }, el('p', { class: 'say' }, t), el('div', { class: 'keys' }, k)));
  const no = q => stop(NO[q.no]?.(), toHome(), q.no === 'moved' && q.to && el('a', { class: 'btn primary', href: '/a/' + q.to }, S.pay.newHome));
  /* 整页的结果：头像上一个记号，下面一句话和几个键 */
  const end = (mark, h, ...k) => { scrollTo(0, 0); put(host, el('div', { class: 'subdone' }, el('div', { class: 'medal' }, avatar(a, 84), mark && el('i', { class: mark }, mark === 'ok' ? icon('check', 17, 3) : mark === 'wait' ? el('span', { class: 'spin sm' }) : icon('close', 16, 3))), el('h1', {}, h), k)); };
  if (p.no) { no(p); return; } return { a, p, get, host, home, work, name, top, stop, no, end, toHome };
}
/* 选金额：四个常用的，或自己填。只有一处写着数 */
export function amounts(one, label, changed) {
  const amt = el('input', { inputmode: 'decimal', maxlength: 10, name: 'amount', 'aria-label': label, placeholder: S.pay.else, onfocus: () => { if (!one.other) { one.other = true; one.amount = amt.value; changed(); } }, oninput: () => { one.amount = amt.value.trim(); changed(); } }), own = el('label', { class: 'pick own' }, amt, el('small', {}, 'USDC')), tiles = ['3', '5', '10', '20'].map(v => el('button', { type: 'button', class: 'pick', role: 'radio', 'data-v': v, onclick: () => { one.other = false; one.amount = v; changed(); } }, el('b', {}, v), el('small', {}, 'USDC')));
  if (one.other) amt.value = one.amount;
  return { box: el('div', { class: 'picks', role: 'radiogroup', 'aria-label': label }, tiles, own), paint: () => { for (const t of tiles) t.setAttribute('aria-checked', String(!one.other && t.dataset.v === one.amount)); own.classList.toggle('on', one.other); if (!one.other) amt.value = ''; } };
}
export const purse = (one, change) => el('div', { class: 'purse' }, one.w.icon ? el('img', { src: one.w.icon, alt: '', width: 26, height: 26 }) : icon('wallet', 22), el('span', {}, el('b', {}, one.w.name), el('small', {}, el('span', { class: 'mono' }, short(one.from)), one.bal ? ' · ' + S.pay.has(usdc(one.bal.usdc)) : '')), btn(S.pay.other, () => { store.del('wallet'); change(); }, 'linkbtn'));
export const noWallet = () => [el('p', { class: 'hint' }, S.pay.needWallet), location.protocol === 'https:' && el('div', { class: 'links' }, W.inWallet(location.href).map(([n, h]) => el('a', { href: h }, n)))];
export const fine = (label, ...k) => el('details', { class: 'subfine' }, el('summary', {}, label, icon('down', 15)), k);
/* 完整地址一格；地址换了就重画 */
export const dest = () => { const d = el('dd'); return { d, aim: to => put(d, grouped(to), copyKey(to)) }; };
