#!/usr/bin/env node
// 从小店走到 Eravon 网页端再回来，用真的网页端包、真的合约：node tools/eravon.mjs <网页端包的目录>
//   样张世界要先起着，而且是刚搭好的：`收取订阅` 会把链拨快，链上时刻跑到浏览器前头，单子一签就过期。另起一份站点，用样张数据的副本，前面挡一层本机 HTTPS，因为网页端只在 HTTPS 上跑。
//   两个地方：https://nedavah.test 是站点，https://eravon.nedavah.test 是网页端；节点是样张的那条测试链。
import { spawn, execFileSync } from 'node:child_process'; import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'; import http from 'node:http'; import https from 'node:https'; import { tmpdir } from 'node:os'; import { join } from 'node:path';
import * as L from './lib.mjs'; import { browser, fakeWallet, K } from './uitest.mjs';
const PKG = process.argv[2] || join(L.ROOT, 'kit/eravon-web'), OUT = process.env.OUT || join(L.WORLD, 'flows'), J = JSON.stringify, nap = L.sleep; if (!existsSync(join(PKG, 'core.wasm'))) { console.error('没有网页端包：' + PKG); process.exit(1); } mkdirSync(OUT, { recursive: true });
const T = mkdtempSync(join(tmpdir(), 'ned-erv-')), kids = [], over = code => { for (const k of kids) k.kill(); rmSync(T, { recursive: true, force: true }); process.exit(code); }; for (const s of ['SIGINT', 'SIGTERM']) process.on(s, () => over(1)); process.on('exit', () => { for (const k of kids) k.kill(); });
const PORT = 8840, SITE = 'https://nedavah.test', ERV = 'https://eravon.nedavah.test', nodes = ['a', 'b', 'c'].map(x => `https://node-${x}.test`);
/* ---------- 站点与网页端 */
cpSync(PKG, join(T, 'eravon'), { recursive: true }); const site = JSON.parse(readFileSync(join(L.ROOT, 'deploy/site/eravon/site.json'), 'utf8'));
Object.assign(site, { home: SITE + '/', back: [SITE + '/'], chains: { [L.CHAIN]: { name: '测试链', rpc: nodes, logs: '' } } }); site.eravon.api = { receipts: SITE + '/api/shop/receipts', orders: SITE + '/api/shop/receipts', notifyBind: '' }; site.eravon.relays = []; site.eravon.fileHosts = [];
writeFileSync(join(T, 'eravon/site.json'), J(site)); for (const f of readdirSync(join(L.ROOT, 'deploy/site/eravon/img'))) cpSync(join(L.ROOT, 'deploy/site/eravon/img', f), join(T, 'eravon/img', f));
cpSync(join(L.WORLD, 'data'), join(T, 'data'), { recursive: true }); let conf = readFileSync(join(L.WORLD, 'config.toml'), 'utf8').replace(/^listen = .*/m, `listen = "127.0.0.1:${PORT}"`).replace(/^origin = .*/m, `origin = "${SITE}"`).replace(/^data = .*/m, `data = ${J(join(T, 'data'))}`); conf += `\n[eravon]\norigin = "${ERV}"\nfiles = ${J(join(T, 'eravon'))}\nreads = ${J([...nodes, SITE, 'https://api.cow.fi'])}\n`; writeFileSync(join(T, 'config.toml'), conf, { mode: 0o600 });
kids.push(spawn(process.env.BIN || join(L.ROOT, 'target/release/nedavah'), [join(T, 'config.toml')], { stdio: ['ignore', 'ignore', 'inherit'] }));
execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '2', '-subj', '/CN=nedavah.test', '-keyout', join(T, 'k.pem'), '-out', join(T, 'c.pem')], { stdio: 'ignore' });
const cors = { 'access-control-allow-origin': '*', 'access-control-allow-headers': 'content-type', 'access-control-allow-methods': 'POST' };
const front = https.createServer({ key: readFileSync(join(T, 'k.pem')), cert: readFileSync(join(T, 'c.pem')) }, (q, r) => {
  const node = /^node-/.test(q.headers.host || ''); if (node && q.method === 'OPTIONS') { r.writeHead(204, cors); return r.end(); } const at = new URL(node ? L.RPC : `http://127.0.0.1:${PORT}`);
  const up = http.request({ host: at.hostname, port: at.port, path: node ? '/' : q.url, method: q.method, headers: node ? { 'content-type': 'application/json', 'content-length': q.headers['content-length'] } : q.headers }, a => { r.writeHead(a.statusCode, node ? { ...cors, 'content-type': 'application/json' } : a.headers); a.pipe(r); }); up.on('error', () => { r.writeHead(502); r.end(); }); q.pipe(up);
}).on('upgrade', (q, s) => s.destroy()); await new Promise(r => front.listen(0, '127.0.0.1', r));
for (let i = 0; i < 100 && !await fetch(`http://127.0.0.1:${PORT}/api/config`).then(r => r.ok, () => false); i++) await nap(100);
const local = async (p, o) => { const r = await fetch(`http://127.0.0.1:${PORT}/api${p}`, o && { method: 'POST', body: J(o), headers: { 'content-type': 'application/json' } }), j = await r.json(); if (!r.ok) throw new Error(p + ' ' + J(j.error)); return j; }, sample = (v, o) => local('/sample/' + v, o);
const b = await browser([`--host-resolver-rules=MAP * 127.0.0.1:${front.address().port}`, '--ignore-certificate-errors']), scene = JSON.parse(readFileSync(join(L.WORLD, 'scene.json')));
/* ---------- 一位读者：外部钱包里有测试用的 USDC 与 ETH；网页端的键照它自己的词来按 */
const rpc = async (method, params) => { const r = await (await fetch(L.RPC, { method: 'POST', headers: { 'content-type': 'application/json' }, body: J({ jsonrpc: '2.0', id: 1, method, params }) })).json(); if (r.error) throw new Error(r.error.message); return r.result; };
const PIN = '7k2m9q4x', dl = join(T, 'down'); mkdirSync(dl);
async function reader(purse, o = {}) {
  const t = await b.tab({ wallet: purse, dark: !!process.env.DARK, ...o }); t.phone = o.phone; await t.cdp('Browser.setDownloadBehavior', { behavior: 'allow', downloadPath: dl }).catch(() => { });
  const spot = (x, q) => `(() => { const c = s => String(s).replace(/[\\u2060\\u2066-\\u2069\\u200e\\u200f]/g, '').replace(/\\s+/g, ' ').trim(), w = ${x}, top = [...document.querySelectorAll('dialog[open]:not([data-closing])')].at(-1) || document, l = [...top.querySelectorAll(${J(q)})].filter(e => e.checkVisibility() && !e.disabled && (c(e.textContent) === w || c(e.getAttribute('aria-label') || '') === w || [...e.querySelectorAll('.ev-row-title,.ev-opt-name')].some(y => c(y.childNodes[0]?.textContent || '') === w))), e = l.at(-1); if (!e) return false; document.querySelectorAll('[data-hit]').forEach(x => x.removeAttribute('data-hit')); e.setAttribute('data-hit', ''); return true; })()`;
  const press = async (what, x, q, secs) => { await quiet(); await t.until('键「' + what + '」', spot(x, q), secs); for (let i = 0; ; i++) { await nap(350); try { return await t.click('[data-hit]'); } catch (e) { if (i > 5) throw e; await t.until(what, spot(x, q), secs); } } };
  t.tap = (w, q = 'button,a,summary', secs = 15) => press(w, J(w), q, secs); t.key = (w, secs = 15) => press(w, w[0] === '=' ? J(w.slice(1)) : `EW.t(...${J(w.split('|'))})`, 'button,a,[role=button],summary,label.ev-check,label.ev-file', secs);
  /* 列表里的第一单。名字在同步之后会补上第几期，所以每次按之前重读 */ t.first = async () => { for (let i = 0; ; i++) try { return await t.key('=' + await t.ev(`EW.host.snapshot('orders').all[0].name`), 3); } catch (e) { if (i > 5) throw e; } };
  t.see = (x, secs = 20) => t.until('看到「' + x + '」', `document.body.innerText.includes(${J(x)})`, secs);
  t.at = async (...s) => { const end = Date.now() + 40000; for (;;) { const n = await t.ev(`window.EW?.router?.cur?.state || location.href`).catch(() => ''); if (s.some(x => x.endsWith('*') ? n.startsWith(x.slice(0, -1)) : n === x)) return n; if (Date.now() > end) throw new Error(`没有走到 ${s}，停在 ${n}：` + (await t.ev('document.body.innerText').catch(() => '')).slice(0, 500) + t.errs.join(' | ')); await nap(80); } };
  /* 换屏的动画没停，键与格都会挪 */ const quiet = () => t.until('动画停下', `!document.documentElement.matches(':active-view-transition') && !document.querySelector('dialog[data-closing]') && !document.getAnimations().some(a => a.playState === 'running' && a.effect.getComputedTiming().iterations !== Infinity)`);
  t.put = async (i, v) => { await quiet(); await t.until('第 ' + i + ' 格', `(() => { const l = [...document.querySelectorAll('dialog[open] input, #ev-main input, #ev-root input')].filter((e, k, a) => a.indexOf(e) === k && e.checkVisibility() && !e.disabled && !['checkbox', 'file'].includes(e.type)), e = l[${i}]; if (!e) return false; e.focus(); e.select?.(); return true; })()`); await nap(120); await t.cdp('Input.insertText', { text: v }); }; return t;
}
async function purse() { const k = await K.generate(); await rpc('anvil_setBalance', [k.address, '0x8ac7230489e80000']); await L.fund(k.address, 100); await rpc('anvil_impersonateAccount', [k.address]); return fakeWallet(k, { chainId: L.CHAIN, send: x => rpc('eth_sendTransaction', [x]), rpc }); }
async function setup(t) {
  await t.key('WSetupNew'); await t.at('new-words'); await t.key('IdShowNewWords'); await t.at('new-words.shown'); const w = await t.until('十二词', `(() => { const w = [...document.querySelectorAll('#ev-main .ev-word-w')].map(x => x.textContent.trim()); return w.length === 12 && w.every(Boolean) ? w : null; })()`);
  await t.key('IdDoCopied'); await t.at('new-check'); await t.until('填三个', `document.querySelectorAll('.ev-word--pick').length === 3`); const p = await t.ev(`[...document.querySelectorAll('.ev-word--pick .ev-word-n')].map(x => +x.textContent - 1)`); for (let i = 0; i < 3; i++) await t.put(i, w[p[i]]);
  await t.key('WSetupContinue'); await pin(t); return w;
}
async function pin(t) { await t.at('passcode-set'); await t.put(0, PIN); await t.put(1, PIN); await t.key('WSetupContinue'); }
async function backup(t) { await t.at('backup-file', 'backup-file.stale'); await t.key('WSetupFileGet'); await t.at('backup-file.made'); await t.key('WSetupContinue'); await t.at('setup-done*'); }
/* 另一个浏览器：只有十二个词 */
async function bring(u, mine) { await u.go(ERV + '/', 'true'); await u.at('start'); await u.key('PinRecoverTitle'); await u.at('restore'); await u.key('IdTabWords'); await u.at('restore-words'); for (let i = 0; i < 12; i++) await u.put(i, mine[i]); await u.key('WSetupContinue'); await pin(u); await u.at('restore-scan.done'); }
const item = scene.zik.ahe.root, shop = await local('/shops/' + item);
/* 一件数字商品，押金够，买得到 */ const one = shop.items.find(i => i.title.startsWith('四季')) || shop.items.find(i => i.kind === 'digital' && !i.soldOut);
let bad = 0; const only = process.argv.slice(3), walk = async (name, f) => { if (only.length && !only.some(x => name.includes(x))) return; const t0 = Date.now(); try { await f(); console.log('✓', name, Math.round((Date.now() - t0) / 1000) + ' 秒'); } catch (e) { bad++; console.log('✗', name, '：', e.stack.split('\n').slice(0, 4).join('\n')); for (const [i, t] of (walk.on || []).entries()) await t.shot(join(OUT, `eravon-bad-${i}.png`)).catch(() => { }); } };
/* 从商品页到付款地址 */
async function order(t, say = () => { }, what = one) {
  await t.go(`${SITE}/a/${item}/shop/${what.id}`, `!!document.querySelector('.gbuy .btn')`); await t.until('付款键', `!document.querySelector('.gbuy .gkeys .btn.primary')?.disabled`); await nap(700); await t.click('.gbuy .gkeys .btn.primary'); await t.until('两个去处', `document.querySelectorAll('.sheet [data-pay]').length === 2 && document.querySelector('.sheet [data-pay]').dataset.pay === 'web'`); await nap(400); await t.shot(join(OUT, 'eravon-sheet.png')); await t.click('.sheet [data-pay=web]');
  await t.at('entry.need-key', 'unlock*', 'pay*'); await say();
}
const sign = async t => {
  await t.at('pay.payout-empty', 'pay.ready'); if (await t.ev(`EW.router.cur.state`) === 'pay.payout-empty') { await t.put(0, t.home); await t.key('PlPayoutSave'); } await t.at('pay.ready'); await t.shot(join(OUT, 'eravon-pay.png')); await t.key('WPayPlace'); await t.at('pay-confirm*'); await t.key('PhoneSignOrder'); await t.at('pay-sign.signed'); await t.key('WizardNext');
  await t.at('order-save.need'); await t.key('WFundsSaveGet'); await t.at('order-save.saved'); await t.key('WizardNext').catch(() => { }); await nap(400); await t.key('WFundsSaveKept'); await t.key('WizardNext'); await t.at('receipt-hand.held'); await t.key('WizardNext'); await t.at('pay-address*');
};
let words, at;
await walk('没有钱包的读者从商品页付款，回到本站，卖家开案、交付，在网页端确认收货', async () => {
  const w = await purse(), t = await reader(w); walk.on = [t]; t.home = w.address; await order(t, async () => { await t.key('WizardNext'); await t.at('start.pending'); words = await setup(t); await backup(t); await t.key('WSetupContinue'); });
  await sign(t); await t.shot(join(OUT, 'eravon-address.png')); await t.key(t.phone ? 'WFundsPayInApp' : 'WFundsPayInjected'); await t.at('pay-arrived*'); await t.shot(join(OUT, 'eravon-arrived.png')); await t.key('=' + await t.ev(`EW.host.snapshot('pay-arrived').back.key`));
  await t.until('回到本站的订单页', `location.origin === ${J(SITE)} && /^\\/orders\\/\\d+\\/0x/.test(location.pathname)`, 20); await t.see('货款已到账'); at = (await t.ev('location.pathname')).split('/').at(-1); await t.shot(join(OUT, 'eravon-back.png'));
  if (!await t.ev(`[...document.querySelectorAll('.keys a')].some(a => a.textContent === '在 Eravon 中打开' && a.href.startsWith(${J(ERV)} + '/?lang=zh#/orders'))`)) throw new Error('「在 Eravon 中打开」没有去网页端');
  /* 卖家那一侧：收到回执、开案、交付；读者没有登录，认的是这台设备记下的单 */
  const seller = new L.User(`http://127.0.0.1:${PORT}`, scene.users.ahe.words); await seller.enter(); const mine = (await seller.api('/shop/orders?mine=true')).waiting.find(x => x.order === at); if (!mine) throw new Error('卖家没有收到回执'); await sample('open-case', { root: item, receipt: mine.receipt }); await t.see('进行中', 40); await sample('deliver', { root: item, order: at }); await t.see('等待确认', 40); await t.shot(join(OUT, 'eravon-delivered.png'));
  /* 网页端：同一个地方接着办，手续费由外部钱包转 ETH */
  await t.go(ERV + '/?lang=zh#/orders'); await t.at('unlock*'); await t.put(0, PIN); await t.at('orders.active'); await t.shot(join(OUT, 'eravon-orders.png')); await t.first(); await t.at('order.await-confirm'); await t.shot(join(OUT, 'eravon-order.png')); if (process.env.FOUND) await t.close();
  /* FOUND=1：换一台只有助记词的设备来确认。已开案的单要网页端自己从链上还原，带这一改的包才走得通 */ let u = t; if (process.env.FOUND) { u = await reader(w); walk.on = [u]; await bring(u, words); await u.key('WSetupContinue'); await backup(u); } await u.go(ERV + '/?lang=zh#/orders'); await u.at('unlock*'); await u.put(0, PIN); await u.at('orders.active'); await u.first(); await u.at('order.await-confirm'); await rpc('anvil_setBalance', [await u.ev(`EW.host.snapshot('vault').anchor`).catch(() => ''), '0xde0b6b3a7640000']).catch(() => { });
  await u.key('WOrdConfirmSelf'); await u.at('confirm-send.review'); await u.shot(join(OUT, 'eravon-confirm.png')); await u.key('BoConfirmSend'); await u.at('confirm-send.done', 'tx-run.done'); await u.go(`${SITE}/orders/${L.CHAIN}/${at}`, `!!document.querySelector('.phead')`); await u.see('已放款', 40);
});
await walk('签了单没有付款，换一台设备凭助记词找回', async () => {
  const w = await purse(), t = await reader(w), ids = []; walk.on = [t]; t.home = w.address; let mine; await order(t, async () => { await t.key('WizardNext'); await t.at('start.pending'); mine = await setup(t); await backup(t); await t.key('WSetupContinue'); }); await sign(t); await t.close();
  const u = await reader(w); walk.on = [u]; await bring(u, mine); await u.shot(join(OUT, 'eravon-found.png')); const f = await u.ev(`EW.host.snapshot('restore-scan').scan`); if (f.viewOnly !== 0 || !await u.ev(`document.body.innerText.replace(/[\\u2060\\u2066-\\u2069]/g, '').includes(EW.t('WSetupScanFound', 1).replace(/[\\u2060\\u2066-\\u2069]/g, ''))`)) throw new Error('没有找回：' + J(f)); await u.close();
});
await walk('登录着的读者在网页端分两段付一单约稿，交付时收到通知', async () => {
  const com = shop.items.find(i => i.kind === 'commission' && !i.soldOut), w = await purse(), t = await reader(w, { phone: true }); walk.on = [t]; t.home = w.address; const u = new L.User(`http://127.0.0.1:${PORT}`); await u.enter('stage' + Date.now().toString(36).slice(-5), '分段付款的人', '');
  await t.go(SITE + '/me', `!!document.querySelector('.page')`); await t.until('登录键', `[...document.querySelectorAll('.top button, .page button')].some(e => e.textContent.trim() === '登录' && e.checkVisibility())`); await t.tap('登录', '.top button,.page button'); await t.until('钱包列好', `!!document.querySelector('.sheet [data-rdns]')`); await nap(300); await t.tap('用助记词登录', '.sheet button'); await t.until('格', `!!document.querySelector('.sheet textarea')`); await t.ev(`document.querySelector('.sheet textarea').focus()`); await t.cdp('Input.insertText', { text: u.words }); await t.tap('登录', '.sheet footer button'); await t.until('登录好', `!document.querySelector('.mask')`, 15);
  const seller = new L.User(`http://127.0.0.1:${PORT}`, scene.users.ahe.words); await seller.enter();
  const through = async n => {
    await sign(t); await t.key(t.phone ? 'WFundsPayInApp' : 'WFundsPayInjected'); await t.at('pay-arrived*'); await t.key('=' + await t.ev(`EW.host.snapshot('pay-arrived').back.key`)); await t.until('回到本站的订单页', `location.origin === ${J(SITE)} && /^\\/orders\\/\\d+\\/0x/.test(location.pathname)`, 20); const o = (await t.ev('location.pathname')).split('/').at(-1);
    let r; for (let i = 0; i < 40 && !(r = (await seller.api('/shop/orders?mine=true')).waiting.find(x => x.order === o)); i++) await nap(500); await sample('open-case', { root: item, receipt: r.receipt }); await t.see('进行中', 40); await sample('deliver', { root: item, order: o }); await t.see('等待确认', 40);
    const note = (await u.api('/me/notices')).notices.filter(x => x.kind === 'bought' && x.data.order === o).map(x => x.data.state); if (note.join() !== 'delivered,opened') throw new Error('第 ' + n + ' 段的通知：' + note);
    await t.go(ERV + '/?lang=zh#/orders'); await t.at('unlock*'); await t.put(0, PIN); await t.at('orders.active'); await rpc('anvil_setBalance', [await t.ev(`EW.host.snapshot('vault').anchor`).catch(() => ''), '0xde0b6b3a7640000']).catch(() => { }); await t.first(); await t.at('order.await-confirm'); await t.key('WOrdConfirmSelf'); await t.at('confirm-send.review'); await t.key('BoConfirmSend'); await t.at('confirm-send.done', 'tx-run.done'); await t.go(`${SITE}/orders/${L.CHAIN}/${o}`, `!!document.querySelector('.phead')`); await t.see('已放款', 40); return o;
  };
  await order(t, async () => { await t.key('WizardNext'); await t.at('start.pending'); await setup(t); await backup(t); await t.key('WSetupContinue'); }, com); await through(1); await t.shot(join(OUT, 'eravon-next.png'));
  await t.see('可支付下一阶段', 20); await t.tap('付款', '.ready button'); await t.until('小窗', `!!document.querySelector('.sheet [data-pay=web]')`); await nap(400); await t.shot(join(OUT, 'eravon-sheet-phone.png')); await t.click('.sheet [data-pay=web]'); await t.at('unlock*'); await t.put(0, PIN); await through(2);
  await t.go(SITE + '/notices', `!!document.querySelector('.notice')`); await t.shot(join(OUT, 'eravon-notices.png')); await t.go(SITE + '/orders', `!!document.querySelector('.oline')`); await t.shot(join(OUT, 'eravon-mine.png'));
});
await b.close(); front.close(); console.log('图在 ' + OUT); over(bad ? 1 : 0);
