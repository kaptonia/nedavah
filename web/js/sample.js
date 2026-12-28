/* 样张专用：一枚测试钱包，钥在浏览器里，只连本机的测试链，花的是测试币。正式站没有这个文件的位置。 */
import { conf } from './session.js';
import { sign } from './typed.js';
import { store, api, toast, S, LANG } from './util.js';
const K = window.AMKeys, unhex = K.unhex, hex = K.hex, c = conf.chains[0]; const curve = () => K.lib(); let id = 0;
const node = async (method, params) => { const r = await (await fetch(c.rpc[0], { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ jsonrpc: '2.0', id: ++id, method, params }) })).json(); if (r.error) throw Object.assign(new Error(r.error.message), { code: r.error.code }); return r.result; };
const num = n => { let h = BigInt(n).toString(16); if (h === '0') return new Uint8Array(0); if (h.length % 2) h = '0' + h; return unhex(h); }, len = (n, o) => n < 56 ? [o + n] : (b => [o + 55 + b.length, ...b])(num(n));
const rlp = x => { if (Array.isArray(x)) { const b = x.map(rlp), n = b.reduce((a, y) => a + y.length, 0), h = len(n, 192), o = new Uint8Array(h.length + n); o.set(h); let i = h.length; for (const y of b) { o.set(y, i); i += y.length; } return o; } if (x.length === 1 && x[0] < 128) return x; const h = len(x.length, 128), o = new Uint8Array(h.length + x.length); o.set(h); o.set(x, h.length); return o; };
async function key() { let k = store.get('sample.key'); if (!k) { k = await K.generate(); store.set('sample.key', k); } if (!store.get('sample.funded')) { await api('/sample/fund', { method: 'POST', body: { address: k.address } }); store.set('sample.funded', 1); } return k; }
async function send(t) {
  const k = await key(), [nonce, gas, block] = await Promise.all([node('eth_getTransactionCount', [k.address, 'pending']), node('eth_estimateGas', [{ from: k.address, to: t.to, data: t.data, value: t.value || '0x0' }]), node('eth_getBlockByNumber', ['latest', false])]), tip = 1000000n, max = BigInt(block.baseFeePerGas || 0) * 2n + tip;
  const f = [num(c.id), num(nonce), num(tip), num(max), num(BigInt(gas) * 12n / 10n), unhex(t.to), num(t.value || 0), unhex(t.data || '0x'), []], raw = p => { const b = rlp(p), o = new Uint8Array(b.length + 1); o[0] = 2; o.set(b, 1); return o; }, s = await (await curve()).signAsync(K.keccak256(raw(f)), unhex(k.priv), { lowS: true });
  return node('eth_sendRawTransaction', ['0x' + hex(raw([...f, num(s.recovery), num(s.r), num(s.s)]))]);
}
const provider = { async request({ method, params = [] }) {
  if (store.get('sample.deny')) { store.del('sample.deny'); throw Object.assign(new Error('User rejected'), { code: 4001 }); }
  switch (method) { case 'eth_requestAccounts': case 'eth_accounts': return [(await key()).address]; case 'eth_chainId': return '0x' + c.id.toString(16); case 'wallet_switchEthereumChain': case 'wallet_addEthereumChain': return null; case 'personal_sign': return K.signPersonal((await key()).priv, new TextDecoder().decode(unhex(params[0]))); case 'eth_sendTransaction': return send(params[0]); case 'eth_signTypedData_v4': return sign(K, (await key()).priv, JSON.parse(params[1])); default: return node(method, params); }
} };
const icon = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28"><rect width="28" height="28" rx="7" fill="#c8904e"/><path d="M7 10h13a1 1 0 0 1 1 1v8H8a1 1 0 0 1-1-1zM7 10l10-3v3M17.500 14.500h.01" fill="none" stroke="#fff" stroke-width="1.800" stroke-linecap="round" stroke-linejoin="round"/></svg>');
const info = Object.freeze({ uuid: 'nedavah-sample', name: LANG === 'zh' ? '样张钱包（测试币）' : 'Sample wallet (test coins)', rdns: 'sample.nedavah', icon }), say = () => dispatchEvent(new CustomEvent('eip6963:announceProvider', { detail: Object.freeze({ info, provider }) }));
addEventListener('eip6963:requestProvider', say); say();
