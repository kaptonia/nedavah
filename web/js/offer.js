/* 小店会话里的报价：卖家写好发一张卡，自己在 Eravon 上架；上了链，买家从这张卡付款。价钱与条款只认链上的，不认卡里写的。 */
import { el, put, api, icon, btn, S, why, sheet, empty, bones, left, toast, confirm } from './util.js';
import { lines } from './bench.js';
import { buy, dealRows, facts, ladder, clauses } from './item.js';
import { bare, sheetOf } from './goods.js';
const kept = new Map(), shown = new Set(), read = (root, ref) => { const k = root + ref, h = kept.get(k); if (h && Date.now() - h.at < 2500) return h.p; const p = api(`/shops/${root}/offers/${ref}`); kept.set(k, { at: Date.now(), p, v: h?.v }); p.then(v => { const x = kept.get(k); if (x) x.v = v; }, () => { }); return p; };
/* 店里有变化：还在页面上的卡重读一遍 */
export const refresh = root => { for (const c of [...shown]) if (!c.box.isConnected) shown.delete(c); else if (c.root === root) c.load(true); };
/* mine：自己发的。get 再下载一次商品包，back 撤回这张卡 */
export function offerCard(v, mine, own) {
  const box = el('button', { type: 'button', class: 'ocard' }), c = { box, root: v.root }; let now = kept.get(v.root + v.ref)?.v;
  const paint = () => { const st = now?.state || 'waiting'; put(box, el('small', {}, S.offer.title), el('b', {}, v.title), el('strong', {}, now?.price || v.price, el('small', {}, ' USDC')), el('span', { class: 'ost ' + st }, S.offer.st[mine && st === 'waiting' ? 'mine' : st], icon('go', 15))); };
  c.load = async fresh => { if (fresh) kept.delete(v.root + v.ref); try { now = await read(v.root, v.ref); paint(); } catch { /* 读不到就留着上一次的样子 */ } };
  box.addEventListener('click', () => open(v, mine && own)); paint(); shown.add(c); c.load(); return box;
}
async function open(v, mine) {
  const undo = () => btn(S.offer.recall, async () => { if (!await confirm({ title: S.offer.recall, text: S.offer.recallSay, yes: S.chat.recall, danger: 1 })) return; try { await mine.back(); s.close(); } catch (e) { toast(why(e)); } }, 'danger');
  const s = sheet({ title: v.title, body: bones(3), foot: [btn(S.close, () => s.close()), null] }); let o; try { o = await api(`/shops/${v.root}/offers/${v.ref}`); } catch (e) { return s.draw({ body: empty(why(e)) }); }
  if (o.state === 'waiting') return s.draw({ body: [el('p', { class: 'say' }, mine ? S.offer.mineSay : S.offer.waitSay), mine && v.pack && btn([icon('down', 18), S.make.download], mine.get, 'primary lg full')], foot: [btn(S.close, () => s.close()), mine ? undo() : null] });
  const com = o.phases.length > 1, first = o.phases[0], links = first.listings, note = p => bare(p.delivery), { about, sheet: deal } = com ? sheetOf(o.description) : { about: o.description };
  s.draw({ body: el('div', { class: 'stack' }, el('p', { class: 'price center' }, o.price, el('small', {}, ' USDC')), about && el('p', { class: 'prewrap body' }, about),
    com && el('ol', { class: 'stages' }, o.phases.map(p => el('li', {}, el('i', {}, p.stage), el('div', {}, el('b', {}, p.title.split(' · ').at(-1)), el('small', {}, S.shop.deliver(left(p.deliveryWindow))), note(p) && el('p', {}, note(p))), el('strong', {}, p.price + ' USDC')))),
    facts([...(deal ? dealRows(deal) : []), !com && [S.make.deliver, left(first.deliveryWindow)], [S.make.confirm, left(o.confirmWindow)], [S.shop.guildK, lines(o.panel), o.panel.length > 1], !com && note(first) && [S.make.note, el('span', { class: 'prewrap' }, note(first)), 1], ...(com ? [] : clauses(first.delivery, o.physical ? 'goods' : 'digital'))]), el('h3', { class: 'mini' }, S.shop.refunds), ladder(o.tiers),
    o.state === 'open' && o.short && el('p', { class: 'warnline' }, S.shop.depositLow), o.state === 'open' && o.backed && el('p', { class: 'note' }, icon('check', 15), S.shop.depositOk), o.state === 'gone' && el('p', { class: 'note' }, S.offer.st.gone)),
  foot: [btn(S.close, () => s.close()), o.order ? el('a', { class: 'btn primary', href: `/orders/${o.order.chain}/${o.order.order}` }, S.offer.order) : o.state === 'open' && !mine ? btn(com ? S.shop.buyStage(1, first.price) : S.shop.buy, () => { s.close(); buy({ links, ship: o.physical, item: { title: v.title, phases: o.phases }, stage: { ...first, title: first.title.split(' · ').at(-1) }, root: v.root }); }, 'primary', { disabled: o.short }) : mine && o.state === 'gone' ? undo() : null] });
}
