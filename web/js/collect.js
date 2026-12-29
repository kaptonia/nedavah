/* 收取订阅：作者自己来收，一笔交易收齐。站点只列出谁的到期了；手续费由作者的钱包付给网络。 */
import { el, put, api, icon, btn, S, why, act, errLine, clearErr, empty, bones, usdc, short, utcDay, confirm } from './util.js';
import { conf, me, openLogin, onMe, pickWallet } from './session.js';
import { live } from './live.js';
import { title } from './main.js';
import * as W from './wallet.js';
/* 一笔至多这么多份，免得超出网络的上限 */
const EACH = 150, sum = l => l.reduce((n, x) => n + BigInt(x.amount), 0n);
export const owing = a => api(a ? `/companies/${a}/owing` : '/subs/owing');
/* 公司的订阅由它的股东或在任经理人来收，钱只进分红账本 */
export const forCompany = (page, addr) => run(page, addr);
export default page => run(page);
async function run(page, firm) {
  title(S.take.title); const host = el('div', { class: 'wrap subpage slimmer' }), body = el('div', { class: 'takes' }), head = el('header', { class: 'subtop' }, el('a', { class: 'iconbtn', href: firm ? '/c/' + firm : me.v?.root ? '/a/' + me.v.root : '/me', 'aria-label': S.back }, icon('back')), el('div', {}, el('h1', {}, S.take.title), el('p', { class: 'hint' }, firm ? S.co.takeLede : S.take.lede))); put(page, host); put(host, head, body); put(body, bones(2)); let busy = false, wallet = null, off = [];
  const draw = async () => {
    if (busy) return; if (!me.v) return put(body, empty(S.me.login, btn(S.in.go, () => openLogin(), 'primary'))); let v; try { v = await owing(firm); } catch (e) { return put(body, empty(why(e), e.code !== 'E_NOT_AUTHOR' && btn(S.retry, draw))); } if (!host.isConnected || busy) return;
    const l = v.chains.filter(c => c.now.length || c.short.length || c.still.length || c.later || c.had); put(body, v.enough && el('p', { class: 'note' }, icon('check', 17), S.take.enough), !v.verified && el('p', { class: 'note' }, icon('warn', 17), firm ? S.co.closed : S.pay.unverified), l.length ? l.map(c => chain(c, v)) : empty(S.take.none));
  };
  const hold = async (c, v) => { const w = wallet || await pickWallet(), from = await W.connect(w); if (firm ? !await W.belongs(W.chainOf(c.id), firm, from) : from !== v.to) { wallet = null; throw { say: firm ? S.co.notMember(short(from)) : S.take.other(short(v.to)) }; } wallet = w; await W.useChain(w, c); return { w, from }; };
  function chain(x, v) {
    const c = W.chainOf(x.chain), can = v.verified && v.to, all = [...x.now, ...x.short], err = errLine(), out = el('div', { role: 'status' }), box = el('section', { class: 'subcard take' });
    const send = async (data, l, each) => { busy = true; try { const { w, from } = await hold(c, v); for (let i = 0; i < l.length; i += EACH) { put(out, el('p', { class: 'note' }, el('i', { class: 'spin sm' }), S.sub.sending)); const tx = await W.send(w, c, from, c.monthly, data(l.slice(i, i + EACH))), r = await W.receipt(c, tx, () => host.isConnected); if (!r?.ok) throw { say: S.w.failed }; each?.(r.logs); } } finally { busy = false; } };
    const take = async () => { clearErr(box); let n = 0, m = 0; await send(W.chargeOf, all, logs => { for (const g of logs) if (g.address.toLowerCase() === c.monthly) { if (g.topics[0] === W.CHARGED) n++; if (g.topics[0] === W.MISSED) m++; } }); put(box, el('div', { class: 'medal small' }, el('i', { class: n ? 'ok' : 'wait' }, icon(n ? 'check' : 'warn', 17, 3))), el('p', { class: 'took' }, S.take.took(n)), m > 0 && el('p', { class: 'hint center' }, S.take.missed(m)), el('div', { class: 'keys mid' }, btn(S.done, draw, 'sm'))); };
    const end = async () => { if (!await confirm({ title: S.take.endStill, text: S.take.endSay(x.still.length), yes: S.take.endStill })) return; clearErr(box); await send(W.cancelOf, x.still); put(out); await draw(); };
    const line = (k, v) => el('div', {}, el('dt', {}, k), el('dd', {}, v)), row = p => el('li', {}, el('span', {}, el('bdi', {}, p.name || S.take.unnamed), p.project && el('small', {}, p.project)), p.reason && p.reason !== 'closed' && el('small', { class: 'warnline' }, S.take.why[p.reason]), el('b', {}, usdc(p.amount)));
    return put(box, el('dl', { class: 'subrows' }, el('div', { class: 'big' }, el('dt', {}, conf.chains.length > 1 ? S.take.nowOn(c.name) : S.take.now), el('dd', {}, usdc(sum(all)) + ' USDC')), x.had && line(S.take.had, S.take.of(x.had.n, usdc(x.had.sum))), (x.later || []).map(l => line(S.take.later(utcDay(l.at)), S.take.of(l.n, usdc(l.sum)))), all.length > 0 && line(S.take.until, utcDay(v.ends - 1))),
      all.length ? el('details', { class: 'subfine' }, el('summary', {}, S.take.who(all.length), icon('down', 15)), el('ul', { class: 'owers' }, all.map(row))) : null, err, out, all.length > 0 && can && act(S.take.go(all.length), take, 'primary lg full'), x.still.length > 0 && el('div', { class: 'leftover' }, el('p', { class: 'hint' }, S.take.still(x.still.length)), firm ? el('a', { class: 'btn sm', href: `/c/${firm}/proposals` }, S.co.proposals) : can && act(S.take.endStill, end, 'sm')));
  }
  await draw(); if (firm || me.v?.root) off.push(live.topic('author:' + (firm || me.v.root)), live.on('author', () => { clearTimeout(draw.t); draw.t = setTimeout(draw, 500); })); off.push(onMe(draw)); return () => { clearTimeout(draw.t); off.forEach(f => f()); };
}
/* 作者页上的一行：这个月有多少可以收 */
export function owingRow(host, firm) { owing(firm).then(v => { const l = v.chains.flatMap(c => [...c.now, ...c.short]); if (!host.isConnected || !v.chains.length) return; put(host, el('span', { class: 'v' }, S.take.title), l.length ? el('span', {}, usdc(sum(l)) + ' USDC') : null, el('a', { class: 'btn sm' + (l.length ? ' primary' : ''), href: firm ? `/c/${firm}/collect` : '/collect' }, l.length ? S.take.short : S.take.see)); host.hidden = false; }).catch(() => { }); }
