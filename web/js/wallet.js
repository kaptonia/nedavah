/* 浏览器钱包：找到、连上、换链、签名、转 USDC。站点只递话，钱从钱包直接到对方地址。 */
import { conf } from './session.js';
import { S, checksum } from './util.js';
const found = new Map(), K = window.AMKeys;
addEventListener('eip6963:announceProvider', e => { const d = e.detail; if (d?.info?.uuid && d.provider && !found.has(d.info.uuid)) found.set(d.info.uuid, { id: d.info.uuid, rdns: d.info.rdns, name: String(d.info.name || '').slice(0, 40), icon: /^data:image\//.test(d.info.icon || '') ? d.info.icon : null, p: d.provider }); });
export async function wallets() {
  dispatchEvent(new Event('eip6963:requestProvider')); await new Promise(r => setTimeout(r, 160));
  if (!found.size && !window.ethereum) await new Promise(r => { const t = setTimeout(r, 900); addEventListener('ethereum#initialized', () => { clearTimeout(t); r(); }, { once: true }); });
  return found.size ? [...found.values()] : window.ethereum ? [{ id: 'injected', name: S.w.browser, icon: null, p: window.ethereum }] : [];
}
export class WalletError extends Error { constructor(say) { super(say); this.say = say; } }
const code = e => e?.code ?? e?.data?.originalError?.code;
/* 钱包的各种拒绝，换成一句能照着做的话 */
export function told(e, paying = true) {
  if (e instanceof WalletError) return e; const m = String(e?.data?.message || e?.message || ''), c = code(e);
  if (c === 4001 || /denied|rejected|cancel/i.test(m)) return new WalletError(paying ? S.w.denied : S.w.refused); if (c === -32002) return new WalletError(S.w.pending); if (/insufficient funds|gas required exceeds/i.test(m)) return new WalletError(S.w.noGas); if (/exceeds balance/i.test(m)) return new WalletError(S.w.noUsdc);
  if (c === 4900 || c === 4901) return new WalletError(S.w.offline); console.error(e); return new WalletError(S.w.failed);
}
const ask = async (p, method, params) => { try { return await p.request({ method, ...(params ? { params } : {}) }); } catch (e) { throw told(e, method === 'eth_sendTransaction'); } };
export async function connect(w) { const a = await ask(w.p, 'eth_requestAccounts'); if (!a?.[0]) throw new WalletError(S.w.locked); await new Promise(r => setTimeout(r, 500)); return a[0].toLowerCase(); }
export const signText = (w, from, text) => ask(w.p, 'personal_sign', ['0x' + K.hex(new TextEncoder().encode(text)), from]);
/* 有结构的签名：钱包里逐项列出签的是什么 */
export const signTyped = (w, from, domain, type, fields, message) => ask(w.p, 'eth_signTypedData_v4', [from, JSON.stringify({ types: { EIP712Domain: [['name', 'string'], ['version', 'string'], ['chainId', 'uint256'], ['verifyingContract', 'address']].map(([name, t]) => ({ name, type: t })), [type]: fields.map(([name, t]) => ({ name, type: t })) }, primaryType: type, domain, message })]);
const chainNow = async w => parseInt(await ask(w.p, 'eth_chainId'), 16);
export async function useChain(w, c) {
  if (await chainNow(w) === c.id) return; const id = '0x' + c.id.toString(16);
  try { await w.p.request({ method: 'wallet_switchEthereumChain', params: [{ chainId: id }] }); }
  catch (e) { if (code(e) !== 4902 && !/unrecognized chain/i.test(e?.message || '')) throw told(e, false); await ask(w.p, 'wallet_addEthereumChain', [{ chainId: id, chainName: c.nameEn, nativeCurrency: { name: 'Ether', symbol: 'ETH', decimals: 18 }, rpcUrls: c.rpc, ...(c.explorer ? { blockExplorerUrls: [c.explorer] } : {}) }]); }
  if (await chainNow(w) !== c.id) throw new WalletError(S.w.wrongChain(c.name));
}
/* ---------- 直接读链：页面自己问节点，不经站点 */
export async function rpc(c, method, params) {
  let last; for (const u of c.rpc) try { const r = await fetch(u, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }), credentials: 'omit', referrerPolicy: 'no-referrer' }), j = await r.json(); if (j.error) { last = Object.assign(new Error(j.error.message), { code: j.error.code }); continue; } return j.result; } catch (e) { last = e; }
  throw last || new Error('rpc');
}
const word = x => BigInt(x).toString(16).padStart(64, '0'), pad = a => a.slice(2).toLowerCase().padStart(64, '0');
export async function balances(c, a) { const [u, g] = await Promise.all([rpc(c, 'eth_call', [{ to: c.usdc, data: '0x70a08231' + pad(a) }, 'latest']), rpc(c, 'eth_getBalance', [a, 'latest'])]); return { usdc: BigInt(u && u !== '0x' ? u : 0), eth: BigInt(g) }; }
const TRANSFER = '0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef';
export async function fee(c, from, to, units) { const [g, p] = await Promise.all([rpc(c, 'eth_estimateGas', [{ from, to: c.usdc, data: '0xa9059cbb' + pad(to) + word(units) }]), rpc(c, 'eth_gasPrice', [])]); return BigInt(g) * BigInt(p) * 13n / 10n; }
export async function pay(w, c, from, to, units) { await useChain(w, c); if (await chainNow(w) !== c.id) throw new WalletError(S.w.wrongChain(c.name)); return ask(w.p, 'eth_sendTransaction', [{ from, to: c.usdc, value: '0x0', data: '0xa9059cbb' + pad(to) + word(units), chainId: '0x' + c.id.toString(16) }]); }
/* ---------- 订阅合约（contracts/src/Monthly.sol） */
export const send = async (w, c, from, to, data) => { if (await chainNow(w) !== c.id) throw new WalletError(S.w.wrongChain(c.name)); return ask(w.p, 'eth_sendTransaction', [{ from, to, value: '0x0', data, chainId: '0x' + c.id.toString(16) }]); };
export async function receipt(c, tx, alive = () => true) { for (let i = 0; alive() && i < 200; i++) { try { const r = await rpc(c, 'eth_getTransactionReceipt', [tx]); if (r) return { ok: r.status === '0x1', logs: r.logs }; } catch { } await new Promise(r => setTimeout(r, i < 20 ? 1500 : 4000)); } }
export const plain = async (c, a) => { const x = await rpc(c, 'eth_getCode', [a, 'latest']); return !x || x === '0x'; };
const hx = x => x.slice(2).padStart(64, '0'), list = l => word(32) + word(l.length) + l.map(x => hx(x.id)).join('');
export const openOf = t => '0xf8fe4493' + hx(t.salt) + pad(t.to) + word(t.amount) + word(t.months);
export const openPermitOf = (t, p) => '0x2bc175ab' + hx(t.salt) + pad(t.to) + word(t.amount) + word(t.months) + word(p.value) + word(p.deadline) + word(p.v) + p.r + p.s;
export const approveOf = (to, units) => '0x095ea7b3' + pad(to) + word(units), chargeOf = l => '0xd66062ee' + list(l), cancelOf = l => '0xbdccc3f4' + list(l);
export const CHARGED = '0x1acf103236c1f9ea218f4f6eb7e6699cf96b9bc3403fe19e4e0792545cfaf613', MISSED = '0x8860b7f8bd39c9adaff44e5040fd919e77e95f198571f00a1337745681032479';
/* 这个地址此刻是不是这家公司的股东或在任经理人 */
const sign4 = t => '0x' + K.hex(K.keccak256(new TextEncoder().encode(t))).slice(0, 8);
export const belongs = async (c, firm, a) => { const [h, m] = await Promise.all(['holds(address)', 'managerOf(address)'].map(f => rpc(c, 'eth_call', [{ to: firm, data: sign4(f) + pad(a) }, 'latest']))); return [h, m].some(x => BigInt(x.slice(0, 66)) === 1n); };
export const headOf = async c => parseInt(await rpc(c, 'eth_blockNumber', []), 16);
export const nonceOf = async (c, a, at = 'pending') => parseInt(await rpc(c, 'eth_getTransactionCount', [a, at]), 16);
/* 那一笔没了：它那个序号已经被别的交易用掉，又找不到对应的转账，才交回 lost。节点不认得编号不算数，走私有通道的、加速过的都会这样。
   等那一笔上链。钱包加速或换过交易时编号会变，过一会儿就改按转账记录找。没见到不等于没付。 */
export async function settled(c, t, alive = () => true) {
  for (let i = 0, gone = 0; alive(); i++) {
    try {
      const r = t.tx && await rpc(c, 'eth_getTransactionReceipt', [t.tx]); if (r) { if (r.status !== '0x1') return { ok: false, tx: t.tx }; const l = r.logs.find(l => l.address.toLowerCase() === c.usdc && l.topics[0] === TRANSFER && l.topics[2].endsWith(t.to.slice(2).toLowerCase())); return { ok: !!l, tx: t.tx }; }
      if (i > 20 && i % 5 === 0 && t.from) { const l = await rpc(c, 'eth_getLogs', [{ address: c.usdc, topics: [TRANSFER, '0x' + pad(t.from), '0x' + pad(t.to)], fromBlock: '0x' + t.block.toString(16), toBlock: 'latest' }]); const m = l.find(x => BigInt(x.data) === BigInt(t.units)); if (m) return { ok: true, tx: m.transactionHash }; }
      if (i > 24 && i % 5 === 0 && t.tx && Number.isInteger(t.nonce)) { gone = await nonceOf(c, t.from, 'latest') > t.nonce ? gone + 1 : 0; if (gone >= 3) return { lost: true }; }
    } catch { }
    await new Promise(r => setTimeout(r, i < 20 ? 1500 : 4000));
  }
}
/* ---------- 手机：没有钱包插件时 */
export const uri = (c, to, units) => `ethereum:${checksum(c.usdc)}@${c.id}/transfer?address=${checksum(to)}&uint256=${units}`;
export const inWallet = url => { const bare = url.replace(/^https?:\/\//, ''), e = encodeURIComponent(url); return [['MetaMask', 'https://link.metamask.io/dapp/' + bare], ['OKX Wallet', 'https://web3.okx.com/download?deeplink=' + encodeURIComponent('okx://wallet/dapp/url?dappUrl=' + e)], ['Trust Wallet', 'https://link.trustwallet.com/open_url?coin_id=60&url=' + e], ['imToken', 'https://connect.token.im/link/navigate/DappView?url=' + e]]; };
export const chainOf = id => conf.chains.find(c => c.id === id);
export const txLink = (c, tx) => c?.explorer ? `${c.explorer}/tx/${tx}` : null;
