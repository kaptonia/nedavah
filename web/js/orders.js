/* 我的订单。买家的单记在付款的那台设备上；登录着交的收据，换台设备也看得到。 */
import { el, put, api, icon, btn, S, why, empty, bones, act, errLine, clearErr, field, short, copyKey, linkKey, line, store, full, toast, usdc } from './util.js';
import { me, conf, onMe } from './session.js';
import { live } from './live.js';
import { title, go } from './main.js';
import { pic } from './shop.js';
import { buy, relay, said } from './item.js';
import { web, noApp, last, webOrders } from './erv.js';
const at = t => Math.floor(new Date(t) / 1000);
export const stateOf = o => o.before ? (o.before.late ? 'late' : o.before.paid ? 'paid' : o.before.returned ? 'returned' : 'unpaid') : o.outcome || o.status;
const tone = s => ({ released: 'good', refunded: 'none', unpaid: 'none', returned: 'none', late: 'bad', disputed: 'bad', delivered: 'mid', paid: 'mid', opened: 'mid' }[s] || 'none');
export const badge = o => el('span', { class: 'state ' + tone(stateOf(o)) }, S.ord.st[stateOf(o)] || stateOf(o));
export const orderRow = o => { const b = o.before || o; return el('a', { class: 'oline', href: `/orders/${b.chain}/${b.order}` }, el('span', { class: 'gpic s' }, icon('shop', 20), b.image && el('img', { src: pic(b.image), alt: '' })), el('div', {}, el('b', {}, b.title || short(b.order)), el('small', {}, [b.shop, b.price && b.price + ' USDC', o.events?.[0] && full(at(o.events[0].at)), b.at && full(b.at)].filter(Boolean).join(' · '))), badge(o)); };
export default async function (page, chain, order) { return order ? one(page, chain, order) : list(page); }
async function list(page) {
  title(S.ord.title); let me0 = me.v?.address; const host = el('div', { class: 'wrap col' }), body = el('div'), err = errLine(), i = el('input', { class: 'inp mono', name: 'find', placeholder: S.ord.find, 'aria-label': S.ord.find, spellcheck: 'false' });
  put(page, host); put(host, el('div', { class: 'bar' }, el('h1', { class: 'ptitle' }, S.ord.title), web() && el('a', { class: 'btn sm', href: webOrders(), target: '_blank', rel: 'noopener' }, S.ord.web, icon('out', 14))), body, el('form', { class: 'panel', onsubmit: e => e.preventDefault() }, field(S.ord.find, i), err, el('div', { class: 'keys end' }, act(S.ord.look, async () => { clearErr(host); const t = i.value.trim(); if (/^0x[0-9a-fA-F]{40}$/.test(t)) { for (const c of conf.shops) try { await api(`/shop/orders/${c.id}/${t.toLowerCase()}`); return go(`/orders/${c.id}/${t.toLowerCase()}`); } catch (e) { if (e.status !== 404) throw e; } throw { say: S.ord.nowhere }; } if (!t) return i.focus(); const o = await relay(t); said(o); go(`/orders/${o.chain}/${o.order}`); }))));
  const draw = async () => {
    const kept = store.get('orders', []), all = [...kept]; let mine = [], bad = null; if (me.v) try { mine = (await api('/shop/orders?mine=true')).bought; } catch (e) { bad = e; } for (const x of mine) if (!all.some(y => y.order === x.order)) all.push(x); if (!all.length) return put(body, bad ? empty(why(bad), btn(S.retry, draw)) : empty(S.ord.none));
    let r; try { r = await api('/shop/orders?order=' + all.map(o => o.order).join(',')); } catch (e) { return put(body, empty(why(e), btn(S.retry, draw))); } const seen = new Set(r.orders.map(o => o.order)), rest = (await Promise.all(all.filter(o => !seen.has(o.order)).map(o => api(`/shop/orders/${o.chain}/${o.order}`).catch(() => null)))).filter(Boolean).map(x => x.order || x);
    put(body, bad && el('p', { class: 'note warnline' }, S.ord.partly, btn(S.retry, draw, 'linkbtn')), el('div', { class: 'list' }, [...rest, ...r.orders].map(orderRow)));
  };
  put(body, bones(2)); const back = new URLSearchParams(location.search).get('eravon_receipt'); if (back) { history.replaceState(history.state, '', '/orders'); try { const o = await relay(back); said(o); go(`/orders/${o.chain}/${o.order}`, { replace: true }); return; } catch (e) { err.textContent = why(e); err.classList.add('on'); i.value = back; } }
  await draw(); const off = [live.topic('shop:all'), live.on('shop', draw), onMe(() => { if (me.v?.address !== me0) { me0 = me.v?.address; draw(); } })]; return () => off.forEach(f => f());
}
async function one(page, chain, order) {
  const host = el('div', { class: 'wrap col' }); put(page, host); put(host, bones(2)); let o, timer;
  const draw = async quiet => { try { const r = await api(`/shop/orders/${chain}/${order}`); o = r.order || r; } catch (e) { if (!quiet) put(host, empty(e.status === 404 ? S.ord.nowhere : why(e), btn(S.retry, () => draw()))); return; } clearTimeout(timer); if (o.before) timer = setTimeout(() => draw(true), 4000);
    const b = o.before || o, c = conf.shops.find(x => x.id === +chain), n = o.nextStage, sell = me.v?.root && me.v.root === b.root; title(b.title || S.ord.title);
    put(host, el('div', { class: 'phead' }, el('a', { class: 'iconbtn', href: sell ? '/sell/orders' : '/orders', 'aria-label': S.back }, icon('back')), el('h1', {}, b.title || S.ord.title)), el('div', { class: 'oline big' }, el('span', { class: 'gpic s' }, icon('shop', 20), b.image && el('img', { src: pic(b.image), alt: '' })), el('div', {}, b.price && el('b', {}, b.price + ' USDC'), el('small', {}, b.stages > 1 && S.shop.stageOf(b.stage, b.stages))), badge(o)),
      o.before && el('p', { class: 'say' }, o.before.late ? S.ord.late : o.before.paid ? S.ord.waitOpen(full(o.before.openBy)) : o.before.returned ? S.ord.gotBack : +o.before.held ? S.ord.shortBy(usdc(BigInt(o.before.amount) - BigInt(o.before.held))) : S.ord.waitPay), o.nextOrder && !sell && el('a', { class: 'btn', href: `/orders/${chain}/${o.nextOrder}` }, S.ord.nextOrder(b.stage + 1)), n && !sell && el('div', { class: 'ready panel' }, el('b', {}, S.ord.next), el('p', { class: 'hint' }, S.shop.stageOf(n.stage, b.stages), n.price && ` · ${n.price} USDC`), btn(S.ord.pay, () => nextUp(b, n), 'primary')),
      o.ruling && el('div', { class: 'panel' }, el('h3', {}, S.ord.ruling), o.ruling.note && el('p', {}, o.ruling.note), o.refundBps != null && el('p', { class: 'hint' }, S.shop.back(o.refundBps / 100))),
      el('div', { class: 'keys' }, openIn(b, sell, n && !sell), b.root && el('a', { class: 'btn', href: `/a/${b.root}/shop` }, S.shop.open), conf.sample && o.status === 'opened' && act(S.stage.deliver, () => api('/sample/deliver', { method: 'POST', body: { root: b.root, order: b.order } }), 'ghost'), conf.sample && o.status === 'delivered' && act(S.stage.confirm, () => api('/sample/confirm', { method: 'POST', body: { order: b.order } }), 'ghost')),
      o.events && el('div', { class: 'box' }, o.events.map(e => line(S.ord.ev[e.k] || e.k, full(at(e.at)), c?.explorer && el('a', { class: 'iconbtn sm', href: `${c.explorer}/tx/${e.tx}`, target: '_blank', rel: 'noopener noreferrer', 'aria-label': S.shop.verify }, icon('out', 15))))), el('div', { class: 'box' }, b.shop && line(S.ord.seller, el('a', { href: '/a/' + b.root }, b.shop)), line(S.ord.address, el('span', { class: 'mono' }, short(b.order)), copyKey(b.order)), line(S.ord.chain, c?.name || chain)));
  };
  /* 在签这一单的那一处打开。不知道是哪一处的，两处都给 */
  const openIn = (b, sell, second) => { const by = sell || !web() ? 'app' : store.get('orders', []).find(x => x.order === b.order)?.by || (noApp ? 'web' : null), app = `eravon://order?i=${b.order}&c=${chain}&seat=${sell ? 'seller' : 'buyer'}`, w = first => el('a', { class: 'btn' + (first && !second ? ' primary' : ''), href: webOrders(), target: '_blank', rel: 'noopener' }, by ? S.ord.open : S.ord.openWeb), a = first => [el('a', { class: 'btn' + (first && !second ? ' primary' : ''), href: app }, by ? S.ord.open : S.ord.openApp), linkKey(app)]; return by === 'web' ? w(1) : by === 'app' ? a(1) : last() === 'app' ? [a(1), w()] : [w(1), a()]; };
  const nextUp = (b, n) => buy({ link: n.payLink, ship: false, item: { title: b.title.split(' · ')[0] }, stage: { stage: n.stage, title: n.title || S.shop.stage(n.stage), price: n.price }, root: b.root });
  await draw(); const off = [live.topic('shop:all'), live.on('shop', () => draw(true))]; return () => { clearTimeout(timer); off.forEach(f => f()); };
}
