/* 小店在作者页上的那一面。商品从链上读来；由谁裁决，写在店里。 */
import { el, put, api, icon, btn, S, LANG, why, empty, bones, short, copyKey, sheet } from './util.js';
import { me, needHandle } from './session.js';
import { live } from './live.js';
import { said } from './bench.js';
export const pic = sha => sha ? `/api/shop/images/${sha}.jpg` : null;
export const price = i => i.priceTo ? `${i.price} – ${i.priceTo}` : i.price;
/* 有几档运费的，标出的价钱里已经带着它 */
export const posted = i => i.posted ?? [i, ...(i.parts || [])].some(p => +(p.freight?.postage || 0) > 0);
export const cards = (root, items) => el('div', { class: 'goods' }, items.map(i => el('a', { class: 'gcard', href: `/a/${root}/shop/${i.id}` }, el('span', { class: 'gpic' }, icon('shop', 26), i.image && el('img', { src: pic(i.image), alt: '', loading: 'lazy' }), (i.soldOut || i.held) && el('em', { class: 'tag' }, i.held ? S.shop.held : S.shop.soldOut)), el('b', {}, i.title), el('span', { class: 'gsub' }, el('strong', {}, price(i) + ' USDC'), el('small', {}, posted(i) && S.shop.withPost + ' · ', S.shop.kinds[i.kind], i.stages > 1 && ' · ' + S.shop.stagesN(i.stages))))));
let off = null;
export async function front(host, a) {
  off?.(); const root = a.root, topic = live.topic('shop:' + root), stop = live.on('shop', d => { if (!host.isConnected) return off?.(); if (d.root === root || !d.root) draw(true); }); off = () => { topic(); stop(); off = null; };
  const draw = async quiet => {
    let s; try { s = await api('/shops/' + root); } catch (e) { if (!quiet || e.status === 404) put(host, empty(e.status === 404 ? S.shop.onlySeller : why(e))); return; } if (!host.isConnected) return off?.();
    put(host, s.about && el('p', { class: 'say prewrap' }, s.about), el('div', { class: 'shopbar' }, el('span', { class: 'hint' }, S.shop.guild, ' ', said(s.panel), ' ', S.shop.judged), s.mine ? el('a', { class: 'btn sm', href: '/sell' }, S.nav.sell) : a.here[0] && s.open && btn([icon('chat', 17), S.shop.ask], () => ask(root, a.here[0].address), 'sm')), !s.open && el('p', { class: 'note' }, S.shop.closed), s.items.length ? cards(root, s.items) : empty(s.ready ? S.shop.none : S.shop.reading, s.mine && el('a', { class: 'btn primary', href: '/sell' }, S.sell.add)));
  };
  put(host, bones(2)); await draw();
}
/* 上架或报价之前先选类型：三类各走各的表 */
export const pickKind = (title, done, what = S.sell.what) => { const s = sheet({ title, body: el('div', { class: 'opts' }, [['goods', 'shop'], ['digital', 'file'], ['commission', 'edit']].map(([k, ic]) => el('button', { type: 'button', class: 'opt kindopt', 'data-kind': k, onclick: () => { s.close(); done(k); } }, icon(ic, 22), el('span', { class: 'v' }, el('b', {}, S.shop.kinds[k]), el('small', {}, what[k])), icon('go', 17)))), foot: [btn(S.cancel, () => s.close()), null] }); };
export const ask = (root, address, card) => needHandle(() => import('./talks.js').then(m => m.writeShop(root, address, card)));
