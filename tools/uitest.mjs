// One headless Chrome, one isolated context per tab(), fake EIP-6963 wallet whose key stays in Node.
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const H = new URL('.', import.meta.url).pathname;
createRequire(import.meta.url)(H + '../web/vendor/keys.js'); globalThis.AMKeys._use(await import('../web/vendor/noble-secp256k1.js'));
const K = globalThis.AMKeys, TIDY = readFileSync(H + 'ui-tidy.js', 'utf8'), J = JSON.stringify, nap = ms => new Promise(r => setTimeout(r, ms));
export { K };
/* kit/chrome 在就用它（不在仓里），可以是一只不带界面的浏览器 */ const own = new URL('../kit/chrome', import.meta.url).pathname, CHROME = process.env.CHROME || (existsSync(own) ? own : '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome');
const PHONE = 'Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Mobile Safari/537.36';
export async function browser(more = []) {
  const dir = mkdtempSync(join(tmpdir(), 'ned-'));
  const chrome = spawn('/usr/bin/nice', ['-n', '10', CHROME, '--headless=new', '--lang=zh-CN', '--accept-lang=zh-CN', '--remote-debugging-port=0', '--user-data-dir=' + dir, '--no-first-run', '--no-default-browser-check', '--disable-background-networking', '--disable-component-update', '--disable-sync', '--disable-extensions', '--hide-scrollbars', '--disable-features=BackForwardCache', ...more, 'about:blank'], { stdio: 'ignore' });
  process.on('exit', () => chrome.kill()); for (const s of ['SIGTERM', 'SIGINT', 'SIGHUP']) process.on(s, () => process.exit(1));
  const f = join(dir, 'DevToolsActivePort'); for (let i = 0; i < 600 && !existsSync(f); i++) await nap(100);
  /* 机器忙时，端口写出来了还未必接得上 */ let ws; for (let i = 0; ; i++) { await nap(50 + i * 200); const [port, path] = readFileSync(f, 'utf8').trim().split('\n'); ws = new WebSocket(`ws://127.0.0.1:${port}${path}`); if (await new Promise(r => { ws.onopen = () => r(true); ws.onerror = () => r(false); })) break; if (i > 12) throw new Error('接不上浏览器'); }
  let id = 0; const wait = new Map(), on = new Map();
  ws.onmessage = m => { const d = JSON.parse(m.data); if (d.id) { const [r, x] = wait.get(d.id); wait.delete(d.id); d.error ? x(new Error(d.error.message)) : r(d.result); } else on.get(d.sessionId)?.(d); };
  const raw = (method, params = {}, sessionId) => new Promise((r, x) => { const i = ++id; wait.set(i, [r, x]); ws.send(J({ id: i, method, params, ...(sessionId ? { sessionId } : {}) })); });
  async function tab({ phone = false, dark = false, w = phone ? 390 : 1280, h = phone ? 844 : 900, wallet = null } = {}) {
    const { browserContextId } = await raw('Target.createBrowserContext'), { targetId } = await raw('Target.createTarget', { url: 'about:blank', browserContextId });
    const { sessionId } = await raw('Target.attachToTarget', { targetId, flatten: true }), cdp = (m, p) => raw(m, p, sessionId), errs = [], hits = {};
    const ev = async x => { const r = await cdp('Runtime.evaluate', { expression: x, awaitPromise: true, returnByValue: true, userGesture: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
    on.set(sessionId, async d => {
      if (d.method === 'Network.requestWillBeSent') { const u = d.params.request.url.replace(/^https?:\/\/[^/]+/, '').replace(/0x[0-9a-f]{40}|[0-9a-f]{20}/g, '…').split('?')[0] + (d.params.request.method === 'GET' ? '' : ' ' + d.params.request.method); hits[u] = (hits[u] || 0) + 1; }
      if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text);
      if (d.method === 'Log.entryAdded' && d.params.entry.level === 'error') errs.push(d.params.entry.text + ' ' + (d.params.entry.url || ''));
      if (d.method === 'Runtime.bindingCalled' && d.params.name === '__walletCall') { const { n, q } = JSON.parse(d.params.payload); let out; try { out = { ok: await wallet(q) }; } catch (e) { out = { no: { code: e.code || 4001, message: e.message } }; } await cdp('Runtime.evaluate', { expression: `window.__walletDone(${n},${J(out)})` }); }
    });
    await cdp('Page.enable'); await cdp('Runtime.enable'); await cdp('Log.enable'); await cdp('Network.enable'); await cdp('Emulation.setFocusEmulationEnabled', { enabled: true });
    const size = (W, H, m) => cdp('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: m ? 2 : 1, mobile: m });
    await size(w, h, phone); if (phone) { await cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 }); await cdp('Emulation.setUserAgentOverride', { userAgent: PHONE, platform: 'Linux armv8l' }); }
    await cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: dark ? 'dark' : 'light' }] });
    if (wallet) { await cdp('Runtime.addBinding', { name: '__walletCall' }); await cdp('Page.addScriptToEvaluateOnNewDocument', { source: `(() => { let n = 0; const w = new Map(); window.__walletDone = (i, o) => { const [r, x] = w.get(i); w.delete(i); 'ok' in o ? r(o.ok) : x(Object.assign(new Error(o.no.message), { code: o.no.code })); };
      const provider = { isMetaMask: true, on() {}, removeListener() {}, request: q => new Promise((r, x) => { w.set(++n, [r, x]); __walletCall(JSON.stringify({ n, q })); }) }; window.ethereum = provider;
      const say = () => dispatchEvent(new CustomEvent('eip6963:announceProvider', { detail: Object.freeze({ info: { uuid: '350670db-19fa-4704-a166-e52e178b59d2', name: 'Test Wallet', icon: 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg"/>', rdns: 'test.wallet' }, provider }) })); addEventListener('eip6963:requestProvider', say); say(); })()` }); }
    const until = async (what, x, secs = 10) => { const t = Date.now(); for (;;) { const v = await ev(x).catch(() => null); if (v) return v; if (Date.now() - t > secs * 1000) throw new Error('timed out: ' + what + ' ' + errs.join(' | ')); await nap(60); } };
    const go = async (url, ready = 'true') => { await cdp('Page.navigate', { url }); await until(url, `location.href !== 'about:blank' && document.readyState === 'complete' && document.fonts.status === 'loaded' && (${ready})`); };
    /* a real pointer/touch press on the element, so anything covering it fails the test */
    const click = async q => { const p = await ev(`(() => { const e = document.querySelector(${J(q)}); if (!e) throw new Error('no ' + ${J(q)}); if (e.disabled) throw new Error('disabled ' + ${J(q)}); e.scrollIntoView({ block: 'center' }); const r = e.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2, t = document.elementFromPoint(x, y); if (!(t && (e === t || e.contains(t)))) throw new Error(${J(q)} + ' is covered by ' + (t && t.outerHTML.slice(0, 80))); return { x, y }; })()`);
      if (phone) { await cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [p] }); await cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); }
      else for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await cdp('Input.dispatchMouseEvent', { type, ...p, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: 1 }); };
    const tidy = async () => { const l = await ev(TIDY); if (await ev('document.documentElement.scrollWidth > innerWidth + 1')) l.push('page scrolls sideways'); return l; };
    const shot = async file => { await nap(300); const r = await cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(file, Buffer.from(r.data, 'base64')); };
    return { cdp, ev, until, go, click, tidy, shot, size, errs, hits, close: () => raw('Target.disposeBrowserContext', { browserContextId }) };
  }
  const close = async () => { const gone = new Promise(r => chrome.once('exit', r)); await raw('Browser.close').catch(() => { }); await Promise.race([gone, nap(3000)]); chrome.kill(); try { rmSync(dir, { recursive: true, force: true }); } catch { } };
  return { tab, close, pid: chrome.pid };
}
/* A wallet for tab({wallet}); send(tx) decides what eth_sendTransaction does (e.g. forward to a local anvil). */
export function fakeWallet(key, { chainId = 8453, send, rpc } = {}) {
  const w = async ({ method, params = [] }) => { w.asked.push(method); if (w.deny) { w.deny = false; throw Object.assign(new Error('User rejected the request.'), { code: 4001 }); }
    if (method === 'eth_requestAccounts' || method === 'eth_accounts') return [key.address]; if (method === 'eth_chainId') return '0x' + chainId.toString(16);
    if (method === 'wallet_switchEthereumChain') { chainId = parseInt(params[0].chainId, 16); return null; }
    if (method === 'personal_sign') return K.signPersonal(key.priv, new TextDecoder().decode(K.unhex(params[0])));
    if (method === 'eth_sendTransaction') return send(params[0]); if (rpc) return rpc(method, params);
    throw Object.assign(new Error('unsupported ' + method), { code: 4200 }); };
  w.asked = []; w.address = key.address; return w;
}
