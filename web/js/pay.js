/* 支持：钱包直接转给作者。按下时才向站点要地址，要到的是当场重读过的。 */
import { el, put, api, icon, btn, S, why, toast, act, errLine, clearErr, field, store, usdc, units, copyKey, grouped, day, seg, short, confirm } from './util.js';
import { conf, me, pickWallet } from './session.js';
import { go } from './main.js';
import { open, amounts, purse, noWallet, fine, dest, line, part } from './give.js';
import * as W from './wallet.js';
import { goes } from './company.js';
import { subscribe, canSubscribe } from './sub.js';
/* 没有定价的不能订阅；定了的，价钱写在键下面 */
export const keys = (price, once, monthly) => { const on = price && canSubscribe(); return [el('div', { class: 'pays' }, btn(S.pay.key, once, 'support'), on && btn(S.sub.key, monthly, 'subscribe')), on && el('p', { class: 'hint center' }, S.sub.asks(usdc(price)))]; };
export function supportKey(a, w) {
  if (!a.payout) return el('p', { class: 'note' }, S.pay.noAddress); if (a.enough) return el('div', { class: 'enough' }, el('b', {}, S.pay.enough), el('small', {}, S.pay.enoughSub));
  return keys(a.price, () => support(a.root, w?.id), () => subscribe(a.root, w?.id));
}
export const supportFirm = a => go(`/c/${a}/support`);
export const supportProject = id => go(`/p/${id}/support`);
export const support = (root, work) => go(`/a/${root}/support` + (work ? '?work=' + work : ''));
/* 还没有结果的付款，一位作者一笔，各记各的 */
const sent = { all: () => { const o = store.get('sent', {}); return o && !o.root ? o : {}; }, get: r => sent.all()[r], set: t => store.set('sent', { ...sent.all(), [t.project ? t.root + ':' + t.project : t.root]: t }), del: r => { const o = sent.all(); delete o[r]; store.set('sent', o); } };
const TRANSFER = '0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef', watching = () => el('p', { class: 'note' }, el('i', { class: 'spin sm' }), S.pay.watching);
/* ---------- 支持页：左边选金额，右边付款 */
export default (page, root) => run(page, root);
/* 支持一个项目：同一页，先记下是给哪个项目的，到账后自己对上 */
export async function forProject(page, id) {
  let p; try { p = await api('/projects/' + id); } catch (e) { return put(page, el('div', { class: 'wrap subpage' }, empty(e.status === 404 ? S.proj.gone : why(e)))); }
  if (p.hidden) return go('/p/' + id, { replace: true }); return run(page, p.root, p);
}
/* 支持一家公司：钱进它的分红账本 */
export const forCompany = (page, addr) => run(page, addr, null, true);
/* 名字旁显示公司的作者，付款时可以改给公司 */
export const whom = (a, to) => conf.companies && a.at?.name ? part(S.co.payee, seg([['me', a.name || short(a.root)], ['firm', a.at.name]], 'me', v => v === 'firm' && go(`/c/${a.at.address}/${to}`))) : null;
async function run(page, root, project, firm) {
  const slot = project ? root + ':' + project.id : root, g = await open(page, root, project ? () => S.proj.to(project.title) : S.pay.to, project?.company || firm ? S.co.lede2 : project ? S.proj.lede2(project.author.name || short(root)) : S.pay.lede, project, firm); if (!g) return; const { host, get, toHome, end } = g, name = project?.company ? project.company.name || short(project.company.address) : g.name, work = project ? null : g.work; let p = g.p;
  /* 不署名的付款，别处不留痕迹：先说一声，到账后记进创作者自己的账 */ const mean = (value, payer, c) => !firm && !project?.company && api(project ? `/projects/${project.id}/meant` : `/authors/${root}/meant`, { method: 'POST', body: { chain: c.id, value: String(value), payer } }).then(r => { if (r.no) { g.no(r); throw { quiet: true }; } return r.id; }), tell = (k, body) => k && api('/meant/' + k, { method: 'PUT', body }), unmean = k => k && api('/meant/' + k, { method: 'DELETE' }).catch(() => { });
  const pending = sent.get(slot); if (pending && Date.now() - pending.at < 864e5) { follow(pending); return; }
  const chains = conf.chains.filter(c => p.chains.includes(c.id)), last = store.get('pay', {}), kept = last.amount || '5', one = { amount: kept, other: !['3', '5', '10', '20'].includes(kept), chain: chains.find(c => c.id === last.chain) || chains.find(c => c.id === 8453) || chains[0], w: null, from: null, bal: null };
  const left = el('div', { class: 'subpick' }), card = el('aside', { class: 'subcard' }), err = errLine(), foot = el('div', { class: 'subgo' }), rows = el('dl', { class: 'subrows' }), held = el('div'), to = dest(), sums = amounts(one, S.pay.amount, () => paint()), whole = fine(S.pay.fullAddress, el('dl', {}, el('dt', {}, S.pay.address), to.d)), total = () => { const u = units(one.amount); return u && u > 0n ? u : null; };
  put(left, !project && !firm && !g.work && whom(g.a, 'support'), part(S.pay.amount, sums.box), chains.length > 1 && part(S.pay.chain, seg(chains.map(c => [c.id, c.name]), one.chain.id, v => { one.chain = W.chainOf(v); one.bal = null; paint(); balance(); })));
  put(host, g.top, el('div', { class: 'subgrid' }, left, card)); choose();
  function choose() { left.inert = false; to.aim(p.to); whole.open = !!p.recent; put(card, rows, held, err, foot, el('p', { class: 'hint' }, p.company ? [goes(p.retention), el('br'), S.pay.final] : S.pay.final), whole); paint(); }
  function paint() { const t = total(); sums.paint(); put(rows, line(S.pay.gets(name), t ? usdc(t) + ' USDC' : '—', 'big'), line(S.pay.chain, one.chain.name), line(S.pay.address, [p.recent && el('em', { class: 'tag' }, S.pay.recent(day(p.since))), ' ', el('span', { class: 'mono' }, short(p.to))]), line(S.pay.fee, S.pay.feeSay)); clearErr(card); key(); }
  function key() { const off = { disabled: !total() }; put(held, one.w && purse(one, change)); put(foot, one.w ? act(S.pay.send, send, 'primary lg full', off) : act(S.pay.connect, connect, 'primary lg full', off), act(S.pay.scan, byHand, 'lg full', off)); }
  const balance = async () => { if (one.w) { const w = one.w, c = one.chain, b = await W.balances(c, one.from).catch(() => null); if (one.w === w && one.chain === c) { one.bal = b; put(held, purse(one, change)); } } };
  async function connect() { if (!(await W.wallets()).length) return put(foot, noWallet(), act(S.pay.scan, byHand, 'primary lg full')); const w = await pickWallet(); one.from = await W.connect(w); one.w = w; one.bal = null; key(); balance(); }
  async function change() { one.w = null; key(); try { await connect(); } catch (e) { fail(e); } }
  function fail(e) { if (!e?.quiet) { err.textContent = why(e); err.classList.add('on'); err.scrollIntoView({ block: 'nearest' }); } }
  async function send() {
    clearErr(card); const t = total(), c = one.chain, w = one.w, from = one.from; if (!t) throw { say: S.pay.badAmount }; left.inert = held.inert = true;
    try {
      /* 从打开到按下，地址可能换过：再问一次，不一样就停下 */
      if (!await still()) throw { quiet: true };
      const b = await W.balances(c, from).catch(() => null);
      if (b && b.usdc < t) { for (const o of chains) if (o !== c) { const x = await W.balances(o, from).catch(() => null); if (x && x.usdc >= t && x.eth > 0n) throw { say: S.pay.elsewhere(usdc(t - b.usdc), c.name, o.name) }; } throw { say: S.pay.short2(usdc(t - b.usdc), c.name) }; }
      const f = await W.fee(c, from, p.to, t).catch(() => null); if (b && b.eth < (f ?? 1n)) throw { say: S.pay.noGas(c.name) };
      const block = await W.headOf(c), nonce = await W.nonceOf(c, from).catch(() => null), k = await mean(t, from, c); let tx; try { tx = await W.pay(w, c, from, p.to, t); } catch (e) { unmean(k); throw e; } store.set('pay', { amount: one.amount, chain: c.id });
      const t1 = { root, project: project?.id, nonce, work: work || null, chain: c.id, tx, from, to: p.to, units: String(t), block, at: Date.now(), wallet: w.id, rdns: w.rdns }; sent.set(t1); if (host.isConnected) follow(t1);
    } finally { left.inert = held.inert = false; }
  }
  /* 每条付款的路都先过这一步：地址再问一次，换过就停下 */
  async function still() { const n = await get(); if (n.no) { g.no(n); return false; } if (n.to !== p.to) { p = n; choose(); whole.open = true; fail({ say: S.pay.changed }); return false; } return true; }
  /* 扫码：右边换成码，金额与地址都写在码下面，到账了自己认出来 */
  async function byHand() {
    clearErr(card); if (!await still()) return; let asked = Date.now(), on = true; const c = one.chain, t = total(), k = await mean(t, null, c), q = el('div', { class: 'qr' }), got = el('div', { class: 'gotit' }, watching()), not = new Set(), here = () => on && got.isConnected; q.innerHTML = window.AMQR.svg(W.uri(c, p.to, t), 210); left.inert = true;
    put(card, q, el('p', { class: 'hint' }, S.pay.scanSay), el('dl', { class: 'subrows' }, line(S.pay.amount, [usdc(t), ' USDC', copyKey(usdc(t).replace(/,/g, ''))]), line(S.pay.chain, S.pay.only(c.name)), el('div', { class: 'tall' }, el('dt', {}, S.pay.address), el('dd', {}, grouped(p.to), copyKey(p.to)))), got, el('div', { class: 'keys' }, btn(S.back, () => { on = false; unmean(k); choose(); }), btn(S.pay.paid, () => { on = false; sign({ root, work, chain: c.id, tx: '' }); }, 'primary'))); card.scrollIntoView({ block: 'nearest' });
    let from; try { from = await W.headOf(c); } catch { return; }
    (async () => { while (here()) { await new Promise(r => setTimeout(r, 4000)); if (!here()) return; if (Date.now() - asked > 20000 && !got.dataset.tx) { asked = Date.now(); try { if (!await still()) { on = false; unmean(k); return; } } catch { } }
      try { const l = await W.rpc(c, 'eth_getLogs', [{ address: c.usdc, topics: [TRANSFER, null, '0x' + p.to.slice(2).toLowerCase().padStart(64, '0')], fromBlock: '0x' + from.toString(16), toBlock: 'latest' }]), m = l.find(x => BigInt(x.data) === t && !not.has(x.transactionHash)); /* 金额相同不等于是这位读者付的，问一声 */
        if (m && here() && got.dataset.tx !== m.transactionHash) { got.dataset.tx = m.transactionHash; put(got, el('div', { class: 'ask3' }, el('p', {}, S.pay.isYours(usdc(t), short('0x' + m.topics[1].slice(26)))), el('div', { class: 'keys' }, btn(S.pay.notMine, () => { tell(k, { not: m.transactionHash })?.catch(() => { }); not.add(m.transactionHash); delete got.dataset.tx; put(got, watching()); }, 'sm'), btn(S.pay.mine, () => { on = false; tell(k, { payer: '0x' + m.topics[1].slice(26) })?.catch(e => toast(why(e))); sign({ root, work, chain: c.id, tx: m.transactionHash, units: String(t) }, true); }, 'primary sm')))); } } catch { } } })();
  }
  function again() { sent.del(slot); location.reload(); }
  /* 已发出：等链上的结果。离开再回来，接着等 */
  async function follow(t) {
    const c = W.chainOf(t.chain), link = W.txLink(c, t.tx), keys = el('div', { class: 'keys' }, toHome()); end('wait', S.pay.sent, el('p', { class: 'say' }, S.pay.waiting(usdc(t.units))), el('p', { class: 'hint' }, S.pay.leave), link && el('a', { href: link, target: '_blank', rel: 'noopener noreferrer' }, S.pay.look, icon('out', 14)), keys);
    const late = setTimeout(() => { if (keys.isConnected) keys.append(btn(S.pay.again, async () => { if (await confirm({ title: S.pay.again, text: S.pay.againSay, yes: S.pay.again })) again(); })); }, Math.max(0, 90000 - (Date.now() - t.at)));
    const r = await W.settled(c, t, () => keys.isConnected); clearTimeout(late); if (!r || !keys.isConnected) return; sent.del(slot);
    if (r.lost || !r.ok) return end('no', r.lost ? S.pay.lost : S.pay.failed, el('p', { class: 'say' }, r.lost ? S.pay.lostSay : S.pay.failedSay), el('div', { class: 'keys' }, toHome(), btn(S.retry, again, 'primary')));
    sign({ ...t, tx: r.tx }, true);
  }
  /* 付完：愿意就署名，签一次名认领那一笔 */
  function sign(t, known) {
    const n = el('input', { class: 'inp', maxlength: 30, value: me.v?.name || (me.v?.handle ? '@' + me.v.handle : ''), name: 'name' }), w = el('input', { class: 'inp', maxlength: 140, name: 'words' }), x = known ? null : el('input', { class: 'inp mono', placeholder: '0x…', spellcheck: 'false', name: 'tx' }), box = el('section', { class: 'subclaim' }), say = el('p', { class: 'hint' }), sg = el('span'), vis = v => { quiet = v === 'quiet'; put(say, quiet ? S.pay.quietSay : S.pay.nameSay); put(sg, quiet ? S.pay.signQuiet : S.pay.sign); }; let quiet = false; vis();
    put(box, known && el('h2', {}, S.pay.nameTitle), seg([['open', S.pay.openly], ['quiet', S.pay.quietly]], 'open', vis), say, x && field(S.pay.tx, x, S.pay.txSay), field(S.pay.name, n), field(S.pay.words, w), errLine(), el('div', { class: 'keys ends' }, el('a', { class: 'btn', href: g.home }, known ? S.pay.noName : S.close), act(sg, async () => {
      clearErr(box); const c = W.chainOf(t.chain); if (!n.value.trim()) { n.focus(); return; } let q; for (let i = 0; ; i++) try { q = await api('/supports/challenge', { method: 'POST', body: { chain: t.chain, tx: x ? x.value : t.tx, root, work: t.work, project: project?.id, quiet, name: n.value, words: w.value } }); break; } catch (e) { if (e.code !== 'E_NO_TX' || i > 4 || x) throw e; await new Promise(r => setTimeout(r, 1500)); }
      const ws = await W.wallets(), wl = ws.find(z => t.rdns ? z.rdns === t.rdns : z.id === t.wallet) || await pickWallet(), from = await W.connect(wl); if (from !== q.payer) throw { say: S.pay.otherWallet(short(q.payer)) }; await W.useChain(wl, c);
      await api('/supports', { method: 'POST', body: { nonce: q.nonce, signature: await W.signText(wl, from, q.message) } }); toast(quiet ? S.pay.told : S.pay.named); if (host.isConnected) go(g.home);
    })));
    end(known && 'ok', known ? S.pay.arrived : S.pay.nameTitle, known && el('p', { class: 'say' }, S.pay.thanks(t.units ? usdc(t.units) : '', name)), box);
  }
}
