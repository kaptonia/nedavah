/* 订阅：读者自己开，首月当场付；之后每个月由作者来收（collect.js）。合约每月至多让收一次，金额与收款地址开的时候就定死，读者随时可以取消。
   站点只给一个编号，自己不发交易，也没有钥匙。 */
import { el, put, api, icon, btn, S, why, toast, act, errLine, clearErr, store, usdc, units, checksum, grouped, copyKey, day, seg, empty, confirm, nowS, short, avatar, bones, sheet } from './util.js';
import { conf, me, signedIn, pickWallet } from './session.js';
import { go } from './main.js';
import { live } from './live.js';
import { open, purse, noWallet, fine, dest, line, part } from './give.js';
import * as W from './wallet.js';
import { goes } from './company.js';
import { whom } from './pay.js';
const chainsOf = () => conf.chains.filter(c => c.monthly);
export const canSubscribe = () => chainsOf().length > 0;
const PERMIT = [['owner', 'address'], ['spender', 'address'], ['value', 'uint256'], ['nonce', 'uint256'], ['deadline', 'uint256']];
/* 订阅价由作者自己定，空着就是不开放订阅 */
export const priceInput = v => el('input', { class: 'inp', name: 'price', inputmode: 'decimal', maxlength: 10, 'aria-label': S.sub.priceOf, placeholder: S.sub.unset, value: v ? usdc(v).replace(/,/g, '') : '' }), priceBox = i => el('div', { class: 'pricebox' }, i, el('span', {}, 'USDC')), priceIn = i => { const t = i.value.trim(); if (!t) return null; const u = units(t); if (!u || u > 1000000000000n) { i.focus(); throw { say: S.sub.least }; } return String(u); };
export function setPrice(a, done) { const i = priceInput(a.price); i.setAttribute('autofocus', ''); const s = sheet({ title: S.sub.priceOf, body: [priceBox(i), el('p', { class: 'hint' }, S.sub.priceNote), errLine()], foot: [btn(S.cancel, () => s.close()), act(S.save, async () => { clearErr(s.box); await api(`/authors/${a.root}/price`, { method: 'PUT', body: { amount: priceIn(i) } }); s.close(); done(); })] }); }
export const subscribeFirm = a => go(`/c/${a}/subscribe`);
export const subscribeProject = id => go(`/p/${id}/subscribe`);
export const subscribe = (root, work) => go(`/a/${root}/subscribe` + (work ? '?work=' + work : ''));
/* 作者最早哪天能收下个月：到了下个月，并且离这一次满二十一天。与合约同一个算法 */
const nextDay = () => { const d = new Date(nowS() * 1000); return Math.max(Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + 1, 1) / 1000, nowS() + 21 * 86400); };
/* ---------- 订阅页：左边选，右边结算 */
export default (page, root) => run(page, root);
export async function forProject(page, id) {
  let p; try { p = await api('/projects/' + id); } catch (e) { return put(page, el('div', { class: 'wrap subpage' }, empty(e.status === 404 ? S.proj.gone : why(e)))); }
  if (p.hidden) return go('/p/' + id, { replace: true }); return run(page, p.root, p);
}
export const forCompany = (page, addr) => run(page, addr, null, true);
async function run(page, root, project, firm) {
  const g = await open(page, root, project ? () => S.sub.toProject(project.title) : S.sub.to, project?.company || firm ? S.co.lede3 : S.sub.lede, project, firm); if (!g) return; const { host, get, stop, toHome } = g, work = project ? null : g.work, name = project ? project.title : g.name; let p = g.p;
  const already = async () => { if (!me.v) return; const l = (await api('/subs').catch(() => ({ subs: [] }))).subs.filter(x => x.root === root && (x.project?.id || null) === (project?.id || null)); return l.find(x => x.state === 'active') || l.find(x => x.state === 'opening') || l.find(x => x.alive); }, have = x => stop(x.state === 'opening' ? S.err.E_ON_ITS_WAY : x.state === 'stopped' ? S.err.E_STILL : project ? S.sub.alreadyProject : S.sub.already, toHome(), el('a', { class: 'btn primary', href: '/me/subs' }, S.sub.mine));
  const price = project ? project.price : g.a.price; if (!price) return stop(S.sub.noPrice, toHome()); { const x = await already(); if (x) return have(x); }
  const chains = chainsOf(), last = store.get('pay', {}), one = { months: 12, who: 'none', chain: chains.find(c => c.id === last.chain) || chains[0], w: null, from: null, bal: null };
  const left = el('div', { class: 'subpick' }), card = el('aside', { class: 'subcard' }), err = errLine(), foot = el('div', { class: 'subgo' }), rows = el('dl', { class: 'subrows' }), held = el('div'), to = dest(); to.aim(p.to);
  const units1 = () => BigInt(price);
  const terms = [3, 6, 12].map(n => el('button', { type: 'button', class: 'pick', role: 'radio', 'data-n': n, onclick: () => { one.months = n; paint(); } }, el('b', {}, n), el('small', {}, S.sub.unit)));
  const nm = el('input', { class: 'inp', name: 'name', maxlength: 30, 'aria-label': S.sub.name, placeholder: S.sub.name, value: me.v?.name || '' }), wd = el('input', { class: 'inp', name: 'words', maxlength: 140, 'aria-label': S.sub.words, placeholder: S.sub.words }), signed = el('div', { class: 'subname', hidden: true }, nm, wd), whose = el('p', { class: 'hint' }, S.sub.who.none);
  put(left, !project && !firm && !g.work && g.a.at?.price && whom(g.a, 'subscribe'), part(S.sub.priceOf, el('p', { class: 'asked' }, el('b', {}, usdc(price)), ' USDC')), part(S.sub.months, el('div', { class: 'picks three', role: 'radiogroup', 'aria-label': S.sub.months }, terms)), chains.length > 1 && part(S.pay.chain, seg(chains.map(c => [c.id, c.name]), one.chain.id, v => { one.chain = W.chainOf(v); one.bal = null; paint(); balance(); })),
    el('section', { class: 'subsign' }, el('h2', {}, S.pay.nameTitle), seg([['none', S.pay.noName], ['quiet', S.pay.quietly], ['open', S.pay.openly]], 'none', v => { one.who = v; signed.hidden = v === 'none'; put(whose, S.sub.who[v]); if (v !== 'none') nm.focus(); }), whose, signed));
  put(card, rows, held, err, foot, el('p', { class: 'hint' }, p.company ? [goes(p.retention), el('br'), S.sub.tip] : S.sub.tip), fine(S.sub.fine, el('ul', { class: 'dots' }, S.sub.tips.map(t => el('li', {}, t))), el('dl', {}, el('dt', {}, S.pay.address), to.d, el('dt', {}, S.sub.contract), el('dd', {}, grouped(checksum(one.chain.monthly)), copyKey(checksum(one.chain.monthly))))));
  put(host, g.top, el('div', { class: 'subgrid' }, left, card));
  function paint() {
    const u = units1(); for (const t of terms) t.setAttribute('aria-checked', String(+t.dataset.n === one.months));
    put(rows, line(S.sub.today, usdc(u) + ' USDC', 'big'), line(S.sub.after, S.sub.monthly(usdc(u))), line(S.sub.nextAt, day(nextDay())), line(S.sub.whole(one.months), S.sub.atMost(usdc(u * BigInt(one.months))))); clearErr(card); key();
  }
  function key() {
    put(held, one.w && purse(one, change));
    put(foot, one.w ? act(S.sub.go, send, 'primary lg full') : act(S.pay.connect, connect, 'primary lg full'));
  }
  const balance = async () => { if (one.w) { const w = one.w; one.bal = await W.balances(one.chain, one.from).catch(() => null); if (one.w === w && !busy) key(); } }; let busy = false;
  async function connect() { if (!(await W.wallets()).length) return put(foot, noWallet()); await signedIn(); const x = await already(); if (x) return have(x); const w = await pickWallet(); one.from = await W.connect(w); one.w = w; one.bal = null; key(); balance(); }
  async function change() { one.w = null; key(); try { await connect(); } catch (e) { fail(e); } }
  function fail(e) { if (!e?.quiet) { err.textContent = why(e); err.classList.add('on'); err.scrollIntoView({ block: 'nearest' }); } }
  /* 签名与上链，一步一步亮起来 */
  const steps = list => { const l = list.map(t => el('li', {}, el('i'), el('span', {}, t))), o = el('ol', { class: 'substeps' }, l), at = n => l.forEach((x, i) => { x.className = i < n ? 'ok' : i === n ? 'now' : ''; put(x.firstChild, i < n ? icon('check', 14, 2.8) : i === n ? el('span', { class: 'spin sm' }) : null); }); at(0); return { o, at }; };
  async function send() {
    clearErr(card); const u = units1(), c = one.chain; if (one.who !== 'none' && !nm.value.trim()) { nm.focus(); throw { say: S.sub.needName }; }
    const n = await get(); if (n.no) { g.no(n); throw { quiet: true }; }; if (n.to !== p.to) { p = n; to.aim(p.to); card.querySelector('.subfine').open = true; throw { say: S.pay.changed }; }
    const b = await W.balances(c, one.from).catch(() => null); if (b && b.usdc < u) throw { say: S.pay.short2(usdc(u - b.usdc), c.name) }; if (b && !b.eth) throw { say: S.w.noGas };
    const named = one.who !== 'none', q = await api(`/subs/before?chain=${c.id}&payer=${one.from}`), need = BigInt(q.owed) + u * BigInt(one.months), ask = BigInt(q.allowed) < need; await W.useChain(one.w, c);
    /* 站点给的条款要与页面上写的一样，不一样就不往钱包里送 */
    const t = await api('/subs', { method: 'POST', body: { root, work: work || null, project: project?.id, chain: c.id, payer: one.from, amount: String(u), months: one.months, quiet: one.who === 'quiet', name: named ? nm.value.trim() : '', words: named ? wd.value.trim() : '' } }); if (t.to !== p.to || t.amount !== String(u) || t.months !== one.months) throw { say: S.pay.changed };
    const st = steps([ask && [S.sub.step1, el('small', {}, S.sub.whole1(usdc(need), q.owed !== '0' && usdc(q.owed), usdc(u)))], S.sub.step2, S.sub.sending].filter(Boolean)); let k = 0; busy = true; left.inert = true; held.inert = true; put(foot, st.o);
    try {
      let data = W.openOf(t);
      /* 普通钱包签一次名就够；合约钱包签的名 USDC 未必认，改为发一笔授权 */
      if (ask && await W.plain(c, one.from)) { const deadline = q.now + 3600, x = (await W.signTyped(one.w, one.from, { name: q.name, version: q.version, chainId: c.id, verifyingContract: checksum(c.usdc) }, 'Permit', PERMIT, { owner: checksum(one.from), spender: checksum(c.monthly), value: String(need), nonce: q.nonce, deadline: String(deadline) })).slice(2), v = parseInt(x.slice(128), 16); data = W.openPermitOf(t, { value: need, deadline, v: v < 27 ? v + 27 : v, r: x.slice(0, 64), s: x.slice(64, 128) }); }
      else if (ask) { const r = await W.receipt(c, await W.send(one.w, c, one.from, c.usdc, W.approveOf(c.monthly, need)), () => host.isConnected); if (!r?.ok) throw { say: S.sub.failed }; }
      if (ask) st.at(++k); const tx = await W.send(one.w, c, one.from, c.monthly, data); st.at(++k); store.set('pay', { ...store.get('pay', {}), chain: c.id }); await api('/subs/' + t.id, { method: 'PUT', body: { tx } }).catch(() => { });
      const r = await W.receipt(c, tx, () => host.isConnected); if (r && !r.ok) { for (let i = 0; i < 4 && !await api('/subs/' + t.id, { method: 'DELETE' }).then(() => true, () => false); i++) await new Promise(r => setTimeout(r, 2000)); throw { say: S.sub.failed }; } await landed(t.id);
    } catch (e) { busy = false; if (!host.isConnected) return toast(why(e), 4000); left.inert = false; held.inert = false; key(); balance(); fail(e); throw { quiet: true }; }
  }
  async function landed(id) {
    for (let i = 0; i < 90 && host.isConnected; i++) { const x = (await api('/subs').catch(() => ({ subs: [] }))).subs.find(x => x.id === id); if (x?.state === 'active' || x?.state === 'ended') return g.end('ok', project ? S.sub.doneProject(name) : S.sub.doneFor(name), el('p', { class: 'say' }, S.sub.thanks(usdc(x.amount), project?.company ? project.company.name || short(project.company.address) : g.name), x.next && [el('br'), S.sub.next(day(x.next))]), el('div', { class: 'keys' }, toHome(), el('a', { class: 'btn primary', href: '/me/subs' }, S.sub.mine))); await new Promise(r => setTimeout(r, 1500)); }
  }
  paint();
}
/* 附言每月可以改一次 */
function reword(x, done) { if (x.said) return toast(S.err.E_WORDS_ONCE); const i = el('textarea', { class: 'ta', name: 'words', rows: 3, maxlength: 140, autofocus: true, 'aria-label': S.sub.reword }, x.words), s = sheet({ title: x.words ? S.sub.reword : S.sub.addWords, body: [i, el('p', { class: 'hint' }, S.sub.wordsOnce), errLine()], foot: [btn(S.cancel, () => s.close()), act(S.save, async () => { clearErr(s.box); await api(`/subs/${x.id}/words`, { method: 'PUT', body: { words: i.value } }); s.close(); toast(S.saved2); done(); })] }); }
/* 取消的交易已发出、站点还没读到的那几分钟：不再给键，免得再花一次手续费 */
const leaving = id => Date.now() - (store.get('subs.gone', {})[id] || 0) < 6e5;
/* ---------- 我的订阅 */
export async function mySubs(host) {
  const list = el('div'); host.append(list); put(list, bones(2)); let gone = false;
  const draw = async () => { let l; try { l = (await api('/subs')).subs; } catch (e) { return put(list, empty(why(e), btn(S.retry, draw))); } if (!host.isConnected) return;
    put(list, l.length ? el('div', { class: 'list' }, l.map(x => { const on = x.state === 'active' || x.state === 'opening', st = S.sub.st; const going = x.alive && leaving(x.id); return el('div', { class: 'person line sub' + (on ? '' : ' off') }, avatar({ name: x.name, avatar: x.author?.avatar, root: x.root }, 44), el(x.project?.gone ? 'div' : 'a', x.project?.gone ? {} : { href: x.project ? '/p/' + x.project.id : (x.company ? '/c/' : '/a/') + x.root }, el('b', {}, el('bdi', {}, x.project?.title || x.name || short(x.root))), el('small', {}, S.sub.per(usdc(x.amount)), x.project && [' · ', x.name || short(x.root)]), el('small', { class: ['short', 'revoked'].includes(x.reason) && x.state === 'active' ? 'warnline' : '' }, x.state === 'active' ? [x.enough ? st.enough : st[x.reason], !x.reason && !x.enough && x.next && S.sub.next(day(Math.max(x.next, nowS())))].filter(Boolean).join('，') : going ? st.leaving : x.state === 'stopped' ? st['stop_' + x.reason] || st.stopped : x.state === 'cancelled' && x.reason === 'author' ? st.author : st[x.state])), x.named && x.state === 'active' && el('p', { class: 'mywords' }, x.words && el('span', {}, x.words), btn([icon('edit', 15), x.words ? S.sub.reword : S.sub.addWords], () => reword(x, draw), 'txt')),
      x.state === 'active' ? btn(S.sub.cancel, () => cancel(x, draw), 'sm') : x.alive && !going ? btn(S.sub.onChain, () => ending(x, draw).then(draw), 'sm') : null, !on && !x.alive && (x.project ? x.project.open : x.company ? x.author?.takes : x.author?.verified) && btn(S.sub.again, () => x.project ? subscribeProject(x.project.id) : x.company ? subscribeFirm(x.root) : subscribe(x.root), 'sm')); })) : empty(S.sub.none)); };
  await draw(); return live.on('sub', draw);
}
async function cancel(x, draw) { if (!await confirm({ title: S.sub.cancel, text: S.sub.cancelSay(x.project?.title || x.name || short(x.root)), yes: S.sub.cancel, danger: 1 })) return; try { await api('/subs/' + x.id, { method: 'DELETE' }); await draw(); toast(S.sub.stopped); } catch (e) { return toast(why(e), 4000); } await ending(x, draw); draw(); }
/* 站点这边已经不让作者收了；再由读者自己发一笔，合约里也取消 */
async function ending(x, draw) {
  const gone = on => { const l = { ...store.get('subs.gone', {}) }; if (on) l[x.id] = Date.now(); else delete l[x.id]; store.set('subs.gone', l); };
  try { const c = W.chainOf(x.chain), w = await pickWallet(), from = await W.connect(w); if (from !== x.payer) throw { say: S.pay.otherWallet(short(x.payer)) }; await W.useChain(w, c); toast(S.sub.sending, 6000); const tx = await W.send(w, c, from, c.monthly, W.cancelOf([x])); /* 发出去了：键先收起，没成再放回来 */ gone(true); draw(); const r = await W.receipt(c, tx); if (!r) return; if (!r.ok) { gone(false); throw { say: S.w.failed }; } toast(S.sub.ended); } catch (e) { if (!e?.quiet) toast(why(e), 5000); }
}
