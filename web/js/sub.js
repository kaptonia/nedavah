/* 订阅：读者在钱包里签两次名，一次允许合约从 USDC 余额里扣，一次确认条款。条款在这里拼好，签什么钱包里看得见。
   合约每月至多扣一次，金额与收款地址都写死在条款里；站点只决定这个月扣不扣。 */
import { el, put, api, icon, btn, S, why, toast, act, errLine, clearErr, store, usdc, units, checksum, grouped, copyKey, day, seg, empty, confirm, nowS, short, avatar, bones, sheet } from './util.js';
import { conf, me, signedIn, pickWallet } from './session.js';
import { go } from './main.js';
import { live } from './live.js';
import { open, purse, noWallet, fine, dest, line, part } from './give.js';
import * as W from './wallet.js';
const LEAST = 1000000n, chainsOf = () => conf.chains.filter(c => c.monthly), domain = c => ({ name: 'nedavah monthly', version: '1', chainId: c.id, verifyingContract: checksum(c.monthly) });
export const canSubscribe = () => chainsOf().length > 0;
const TERMS = [['payer', 'address'], ['to', 'address'], ['amount', 'uint96'], ['months', 'uint8'], ['trigger', 'address'], ['salt', 'uint256'], ['deadline', 'uint256']], PERMIT = [['owner', 'address'], ['spender', 'address'], ['value', 'uint256'], ['nonce', 'uint256'], ['deadline', 'uint256']];
/* 订阅价由作者自己定，空着就是不开放订阅。最低一元：每月扣款的链上手续费由站点付 */
export const priceInput = v => el('input', { class: 'inp', name: 'price', inputmode: 'decimal', maxlength: 10, 'aria-label': S.sub.priceOf, placeholder: S.sub.unset, value: v ? usdc(v).replace(/,/g, '') : '' }), priceBox = i => el('div', { class: 'pricebox' }, i, el('span', {}, 'USDC')), priceIn = i => { const t = i.value.trim(); if (!t) return null; const u = units(t); if (!u || u < LEAST || u > 1000000000000n) { i.focus(); throw { say: S.sub.least }; } return String(u); };
export function setPrice(a, done) { const i = priceInput(a.price); i.setAttribute('autofocus', ''); const s = sheet({ title: S.sub.priceOf, body: [priceBox(i), el('p', { class: 'hint' }, S.sub.priceNote), errLine()], foot: [btn(S.cancel, () => s.close()), act(S.save, async () => { clearErr(s.box); await api(`/authors/${a.root}/price`, { method: 'PUT', body: { amount: priceIn(i) } }); s.close(); done(); })] }); }
export const subscribeProject = id => go(`/p/${id}/subscribe`);
export const subscribe = (root, work) => go(`/a/${root}/subscribe` + (work ? '?work=' + work : ''));
/* 下次扣款日，与站点同一个算法：下个月的同一天，最晚 24 日 */
const nextDay = () => { const d = new Date(nowS() * 1000); return Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + 1, Math.min(d.getUTCDate(), 24)) / 1000; };
/* ---------- 订阅页：左边选，右边结算 */
export default (page, root) => run(page, root);
export async function forProject(page, id) {
  let p; try { p = await api('/projects/' + id); } catch (e) { return put(page, el('div', { class: 'wrap subpage' }, empty(e.status === 404 ? S.proj.gone : why(e)))); }
  if (p.hidden) return go('/p/' + id, { replace: true }); return run(page, p.root, p);
}
async function run(page, root, project) {
  const g = await open(page, root, project ? () => S.sub.toProject(project.title) : S.sub.to, S.sub.lede, project); if (!g) return; const { host, get, stop, toHome } = g, work = project ? null : g.work, name = project ? project.title : g.name; let p = g.p;
  const already = async () => me.v && (await api('/subs').catch(() => ({ subs: [] }))).subs.some(x => x.root === root && (x.project?.id || null) === (project?.id || null) && ['active', 'opening'].includes(x.state)), have = () => stop(project ? S.sub.alreadyProject : S.sub.already, toHome(), el('a', { class: 'btn primary', href: '/me/subs' }, S.sub.mine));
  const price = project ? project.price : g.a.price; if (!price) return stop(S.sub.noPrice, toHome()); if (await already()) return have();
  const chains = chainsOf(), last = store.get('pay', {}), one = { months: 12, who: 'none', chain: chains.find(c => c.id === last.chain) || chains[0], w: null, from: null, bal: null };
  const left = el('div', { class: 'subpick' }), card = el('aside', { class: 'subcard' }), err = errLine(), foot = el('div', { class: 'subgo' }), rows = el('dl', { class: 'subrows' }), held = el('div'), to = dest(); to.aim(p.to);
  const units1 = () => BigInt(price);
  const terms = [3, 6, 12].map(n => el('button', { type: 'button', class: 'pick', role: 'radio', 'data-n': n, onclick: () => { one.months = n; paint(); } }, el('b', {}, n), el('small', {}, S.sub.unit)));
  const nm = el('input', { class: 'inp', name: 'name', maxlength: 30, 'aria-label': S.sub.name, placeholder: S.sub.name, value: me.v?.name || '' }), wd = el('input', { class: 'inp', name: 'words', maxlength: 140, 'aria-label': S.sub.words, placeholder: S.sub.words }), signed = el('div', { class: 'subname', hidden: true }, nm, wd), whose = el('p', { class: 'hint' }, S.sub.who.none);
  put(left, part(S.sub.priceOf, el('p', { class: 'asked' }, el('b', {}, usdc(price)), ' USDC')), part(S.sub.months, el('div', { class: 'picks three', role: 'radiogroup', 'aria-label': S.sub.months }, terms)), chains.length > 1 && part(S.pay.chain, seg(chains.map(c => [c.id, c.name]), one.chain.id, v => { one.chain = W.chainOf(v); one.bal = null; paint(); balance(); })),
    el('section', { class: 'subsign' }, el('h2', {}, S.pay.nameTitle), seg([['none', S.pay.noName], ['quiet', S.pay.quietly], ['open', S.pay.openly]], 'none', v => { one.who = v; signed.hidden = v === 'none'; put(whose, S.sub.who[v]); if (v !== 'none') nm.focus(); }), whose, signed));
  put(card, rows, held, err, foot, el('p', { class: 'hint' }, S.sub.tip), fine(S.sub.fine, el('ul', { class: 'dots' }, S.sub.tips.map(t => el('li', {}, t))), el('dl', {}, el('dt', {}, S.pay.address), to.d, el('dt', {}, S.sub.contract), el('dd', {}, grouped(checksum(one.chain.monthly)), copyKey(checksum(one.chain.monthly))))));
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
  async function connect() { if (!(await W.wallets()).length) return put(foot, noWallet()); await signedIn(); if (await already()) return have(); const w = await pickWallet(); one.from = await W.connect(w); one.w = w; one.bal = null; key(); balance(); }
  async function change() { one.w = null; key(); try { await connect(); } catch (e) { fail(e); } }
  function fail(e) { if (!e?.quiet) { err.textContent = why(e); err.classList.add('on'); err.scrollIntoView({ block: 'nearest' }); } }
  /* 签名与上链，一步一步亮起来 */
  const steps = list => { const l = list.map(t => el('li', {}, el('i'), t)), o = el('ol', { class: 'substeps' }, l), at = n => l.forEach((x, i) => { x.className = i < n ? 'ok' : i === n ? 'now' : ''; put(x.firstChild, i < n ? icon('check', 14, 2.8) : i === n ? el('span', { class: 'spin sm' }) : null); }); at(0); return { o, at }; };
  async function send() {
    clearErr(card); const u = units1(), c = one.chain; if (one.who !== 'none' && !nm.value.trim()) { nm.focus(); throw { say: S.sub.needName }; }
    const n = await get(); if (n.no) { g.no(n); throw { quiet: true }; }; if (n.to !== p.to) { p = n; to.aim(p.to); card.querySelector('.subfine').open = true; throw { say: S.pay.changed }; }
    const b = await W.balances(c, one.from).catch(() => null); if (b && b.usdc < u) throw { say: S.pay.short2(usdc(u - b.usdc), c.name) };
    const q = await api(`/subs/before?chain=${c.id}&payer=${one.from}`), deadline = q.now + 3600, need = BigInt(q.owed) + u * BigInt(one.months), salt = '0x' + [...crypto.getRandomValues(new Uint8Array(32))].map(x => x.toString(16).padStart(2, '0')).join(''), ask = BigInt(q.allowed) < need; await W.useChain(one.w, c);
    const st = steps([ask && S.sub.step1, S.sub.step2, S.sub.sending].filter(Boolean)); let k = 0; busy = true; left.inert = true; held.inert = true; put(foot, st.o);
    try {
      let permit = null; if (ask) { permit = { value: String(need), deadline, signature: await W.signTyped(one.w, one.from, { name: q.name, version: q.version, chainId: c.id, verifyingContract: checksum(c.usdc) }, 'Permit', PERMIT, { owner: checksum(one.from), spender: checksum(c.monthly), value: String(need), nonce: q.nonce, deadline: String(deadline) }) }; st.at(++k); }
      const signature = await W.signTyped(one.w, one.from, domain(c), 'Terms', TERMS, { payer: checksum(one.from), to: p.to, amount: String(u), months: one.months, trigger: checksum(c.trigger), salt: String(BigInt(salt)), deadline: String(deadline) }); st.at(++k);
      const r = await api('/subs', { method: 'POST', body: { root, work: work || null, project: project?.id, chain: c.id, payer: one.from, amount: String(u), months: one.months, salt, deadline, signature, permit, quiet: one.who === 'quiet', name: one.who === 'none' ? '' : nm.value.trim(), words: one.who === 'none' ? '' : wd.value.trim() } }); store.set('pay', { ...store.get('pay', {}), chain: c.id }); await landed(r.id);
    } catch (e) { busy = false; if (!host.isConnected) return toast(why(e), 4000); left.inert = false; held.inert = false; key(); balance(); throw e; }
  }
  async function landed(id) {
    for (let i = 0; i < 90 && host.isConnected; i++) { const x = (await api('/subs').catch(() => ({ subs: [] }))).subs.find(x => x.id === id); if (x?.state === 'active' || x?.state === 'ended') return g.end('ok', project ? S.sub.doneProject(name) : S.sub.doneFor(name), el('p', { class: 'say' }, S.sub.thanks(usdc(x.amount), g.name), x.next && [el('br'), S.sub.next(day(x.next))]), el('div', { class: 'keys' }, toHome(), el('a', { class: 'btn primary', href: '/me/subs' }, S.sub.mine))); if (i > 4 && !x) throw { say: S.sub.failed }; await new Promise(r => setTimeout(r, 1500)); }
  }
  paint();
}
/* ---------- 我的订阅 */
export async function mySubs(host) {
  const list = el('div'); host.append(list); put(list, bones(2)); let gone = false;
  const draw = async () => { let l; try { l = (await api('/subs')).subs; } catch (e) { return put(list, empty(why(e), btn(S.retry, draw))); } if (!host.isConnected) return;
    put(list, l.length ? el('div', { class: 'list' }, l.map(x => { const on = x.state === 'active' || x.state === 'opening', st = S.sub.st; return el('div', { class: 'person line sub' + (on ? '' : ' off') }, avatar({ name: x.name, avatar: x.author?.avatar, root: x.root }, 44), el('a', { href: x.project ? '/p/' + x.project.id : '/a/' + x.root }, el('b', {}, el('bdi', {}, x.project?.title || x.name || short(x.root))), el('small', {}, S.sub.per(usdc(x.amount)), x.project && [' · ', x.name || short(x.root)]), el('small', { class: ['short', 'revoked', 'unverified'].includes(x.reason) && x.state === 'active' ? 'warnline' : '' }, x.state === 'active' ? [st[x.reason === 'reader' ? '' : x.reason], S.sub.next(day(x.next))].filter(Boolean).join('，') : x.state === 'stopped' ? st['stop_' + x.reason] || st.stopped : st[x.state])),
      on ? btn(S.sub.cancel, () => cancel(x, draw), 'sm') : x.state === 'stopped' ? btn(S.sub.onChain, () => ending(x).then(draw), 'sm') : null, !on && x.author?.verified && (!x.project || x.project.open) && btn(S.sub.again, () => x.project ? subscribeProject(x.project.id) : subscribe(x.root), 'sm')); })) : empty(S.sub.none)); };
  await draw(); return live.on('sub', draw);
}
async function cancel(x, draw) { if (!await confirm({ title: S.sub.cancel, text: S.sub.cancelSay(x.project?.title || x.name || short(x.root)), yes: S.sub.cancel, danger: 1 })) return; try { await api('/subs/' + x.id, { method: 'DELETE' }); await draw(); toast(S.sub.stopped); } catch (e) { return toast(why(e), 4000); } await ending(x); draw(); }
/* 站点这边已经不扣了；再由读者签一次名，合约里也作废 */
async function ending(x) {
  try { const c = W.chainOf(x.chain), w = await pickWallet(), from = await W.connect(w); if (from !== x.payer) throw { say: S.pay.otherWallet(short(x.payer)) }; await W.useChain(w, c); const signature = await W.signTyped(w, from, domain(c), 'Cancel', [['id', 'bytes32']], { id: x.id }); await api(`/subs/${x.id}/cancel`, { method: 'POST', body: { signature } }); toast(S.sub.ended); } catch (e) { if (!e?.quiet) toast(why(e), 5000); }
}
