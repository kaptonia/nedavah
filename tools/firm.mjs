// 样张里的公司：真的 CHELEK 标准合约，由公共部署器放到它公布的地址；成立、任命、发提案、否决、执行都由持席人的钱包发交易。
import { existsSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs'; import { join } from 'node:path'; import { execFileSync } from 'node:child_process';
import * as L from './lib.mjs';
const { K, ROOT, WORLD, CHAIN, rpc, call } = L, te = new TextEncoder(), raw = h => K.unhex(h.replace(/^0x/, '')), kec = b => K.hex(K.keccak256(typeof b === 'string' ? te.encode(b) : b)), pad = x => String(x).replace(/^0x/, '').toLowerCase().padStart(64, '0'), num = n => pad(BigInt(n).toString(16)), sel = s => kec(s).slice(0, 8);
const DEPLOYER = '0x4e59b44847b379578588920ca78fbf26c0b4956c', LOGIC = 'fd7a30a6e27b91e3d40e1d8bb720a84e1ddd1f76', WANT = { Chelek: '0x' + LOGIC, ChelekWallet: '0x292b0e78b1cdb4de8255b8697b3f707729e84eeb', ChelekLedger: '0x5b372b04f569a3af547adcbdfe1c75a42947ed70', ChelekClock: '0x20c7c508d0ea69bf009983b5197b58abfabe34c3' };
const at2 = (salt, init) => '0x' + kec(raw('ff' + DEPLOYER.slice(2) + salt + kec(raw(init)))).slice(24), MINTER = '0xf39fd6e51aad88f6f4ce6ab8827279cfffb92266', PROXY = `3d602d80600a3d3981f3363d3d373d3d3d363d73${LOGIC}5af43d82803e903d91602b57fd5bf3`;
/* 标准合约的部署码：没有就从旁边的 chelek 仓编译一次。编出来的地址与公布的不同，就不是那份标准 */
function standard() {
  const f = join(ROOT, 'kit/chelek/standard.json'); if (existsSync(f)) return JSON.parse(readFileSync(f)); const from = join(process.env.CHELEK || join(ROOT, '../chelek'), 'base/chelek/standard'), tmp = join(WORLD, 'chelek-build'); mkdirSync(join(ROOT, 'kit/chelek'), { recursive: true });
  execFileSync('forge', ['build', '--offline', '--skip', 'test', '--root', from, '--out', join(tmp, 'out'), '--cache-path', join(tmp, 'cache')], { stdio: 'ignore' }); const o = {};
  for (const [n, k] of [['ChelekWallet', '/wallet'], ['ChelekLedger', '/ledger'], ['ChelekClock', '/clock'], ['Chelek', '']]) { const init = JSON.parse(readFileSync(join(tmp, `out/${n}.sol/${n}.json`))).bytecode.object, salt = kec('chelek/1' + k); o[n] = { salt, init, address: at2(salt, init) }; if (o[n].address !== WANT[n]) throw new Error(`${n} 与公布的地址不同`); } writeFileSync(f, JSON.stringify(o)); return o;
}
const big = async (from, to, data) => { const tx = await rpc('eth_sendTransaction', { from, to, data, gas: '0x1c9c380' }); for (let i = 0; i < 100; i++) { const r = await rpc('eth_getTransactionReceipt', tx); if (r) { if (r.status !== '0x1') throw new Error('没有成功 ' + tx); return r; } await L.sleep(150); } throw new Error('没有上链 ' + tx); };
export async function lay() { for (const c of Object.values(standard())) if ((await rpc('eth_getCode', c.address, 'latest')) === '0x') { await big(MINTER, DEPLOYER, '0x' + c.salt + c.init.slice(2)); if ((await rpc('eth_getCode', c.address, 'latest')) === '0x') throw new Error('没有部署上 ' + c.address); } }
/* 成立一家公司：holders 是 [地址, 席数]，window 是最短否决期（秒），全天候 */
export async function found(name, holders, window = 3600) {
  await lay(); const mask = [...Array(39).fill('f'.repeat(64)), pad('f'.repeat(24))].join(''), seats = holders.reduce((n, h) => n + h[1], 0), hash = kec('charter of ' + name), TH = kec('Holder(address holder,uint256 seats)');
  const salt = kec(raw(kec('Founding(uint256 chain,bytes32 charterHash,uint256 seats,uint256 window,uint256 offset,uint256[40] mask,Holder[] holders)Holder(address holder,uint256 seats)') + num(CHAIN) + hash + num(seats) + num(window) + num(0) + kec(raw(mask)) + kec(raw(holders.map(h => kec(raw(TH + pad(h[0]) + num(h[1])))).join(''))))), a = at2(salt, PROXY);
  if ((await rpc('eth_getCode', a, 'latest')) === '0x') { await big(MINTER, DEPLOYER, '0x' + salt + PROXY); await big(MINTER, a, '0x' + sel('found(bytes32,uint256,uint256,uint256,uint256[40],(address,uint256)[])') + hash + num(seats) + num(window) + num(0) + mask + num(45 * 32) + num(holders.length) + holders.map(h => pad(h[0]) + num(h[1])).join('')); } return a;
}
const must = async p => { const r = await p; if (!r.ok) throw new Error('公司合约拒绝了 ' + r.tx); return r; };
const calls = l => { let h = '', b = ''; for (const c of l) { const d = c.data.replace(/^0x/, ''); h += num(l.length * 32 + b.length / 2); b += pad(c.to) + num(c.value || 0) + num(96) + num(d.length / 2) + d + '0'.repeat((64 - d.length % 64) % 64); } return num(l.length) + h + b; };
export const ask = async (a, sig, ...args) => (await rpc('eth_call', { to: a, data: '0x' + sel(sig) + args.map(x => pad(x)).join('') }, 'latest')).slice(2);
export const count = async a => parseInt(await ask(a, 'proposalCount()'), 16);
/* 发一份提案，交回编号。token、share、issue 只有测试里才用 */
export async function propose(from, a, l, fileHash, { window = 0, token = 0, share = 0, issue = [] } = {}) { const c = calls(l), i = num(issue.length) + issue.map(e => pad(e.holder) + pad(e.payer) + num(e.seats) + num(e.amount)).join(''); await must(call(from, a, '0x' + sel('propose(uint256,(address,uint256,bytes)[],address,uint256,(address,address,uint256,uint256)[],bytes32)') + num(window) + num(192) + pad(token) + num(share) + num(192 + c.length / 2) + pad(fileHash) + c + i)); return await count(a) - 1; }
const one = sig => (from, a, id) => must(call(from, a, '0x' + sel(sig) + num(id))); export const execute = one('executeProposal(uint256)'), finalize = one('finalize(uint256)'), object = one('object(uint256)'), affirm = one('affirm(uint256)');
/* 站点导出的文件夹，照 Chelek 的做法发出：调用与文件哈希都从 proposal.json 来 */
export const post = (from, a, files, o) => { const t = files.find(f => f.name === 'proposal.json').text; return propose(from, a, JSON.parse(t).calls, L.sha(t), o); };
const strs = l => { let h = '', b = ''; for (const s of l) { const x = K.hex(te.encode(s)); h += num(l.length * 32 + b.length / 2); b += num(x.length / 2) + x + '0'.repeat((64 - x.length % 64) % 64); } return num(l.length) + h + b; };
/* 任命经理人要全体确认；确认齐了当场就能执行 */
export async function appoint(holders, a, who, tags) { const id = await propose(holders[0], a, [{ to: a, data: sel('appoint(address,string[])') + pad(who) + num(64) + strs(tags) }], '0x' + kec('appoint ' + who)); for (const h of holders) await affirm(h, a, id); await execute(holders[0], a, id); }
export const dismiss = (from, a, who) => must(call(from, a, '0x' + sel('dismiss(address)') + pad(who)));
export const sell = (from, a, to, n) => must(call(from, a, '0x' + sel('transferSeats(address,uint256)') + pad(to) + num(n)));
export async function succeed(holders, a, next) { const id = await propose(holders[0], a, [{ to: a, data: sel('setSuccessor(address)') + pad(next) }], '0x' + kec('successor ' + next)); for (const h of holders) await affirm(h, a, id); await execute(holders[0], a, id); }
