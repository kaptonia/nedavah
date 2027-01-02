#!/usr/bin/env node
// 样张：一条命令起整个世界。
//   node tools/world.mjs            起测试链、假平台、控制台与站点；头一次先搭好场景。Ctrl-C 全部停下，下次接着用
//   node tools/world.mjs --fresh    从头搭起(先删掉 world/)
//   站点 http://localhost:8800 ，端口可用 SITE_PORT、ROOM_PORT、CHAIN_PORT 改
import { createServer } from 'node:http'; import { existsSync, readFileSync, writeFileSync, rmSync, mkdirSync } from 'node:fs'; import { join } from 'node:path'; import { spawn } from 'node:child_process';
if (process.argv.includes('--fresh')) { const { WORLD, erv, stage } = await import('./lib.mjs'); await erv('down').catch(() => { }); rmSync(WORLD, { recursive: true, force: true }); stage.v = { accounts: [], works: [], art: {} }; mkdirSync(WORLD, { recursive: true, mode: 0o700 }); }
const L = await import('./lib.mjs'), { art } = await import('./art.mjs'), { K, WORLD, ROOT, Zik, User, stage, platform, erv, fund, CHAIN, RPC, sleep, sha } = L;
const SITE_PORT = +(process.env.SITE_PORT || 8800), ROOM_PORT = +(process.env.ROOM_PORT || 8801), SITE = `http://localhost:${SITE_PORT}`, /* 代替 Zikaron 网页端的那一页，照正式站放在另一个主机名上 */ ZK = `http://zikaron.localhost:${SITE_PORT}`, SF = join(WORLD, 'scene.json'); export const scene = existsSync(SF) ? JSON.parse(readFileSync(SF)) : { users: {}, zik: {}, wallets: {}, done: {} }; const save = () => writeFileSync(SF, JSON.stringify(scene, null, 1), { mode: 0o600 });
const ziks = new Map(), zikOf = root => { const e = Object.entries(scene.zik).find(([, z]) => z.root === root); if (!e) throw new Error('这里没有这个身份'); if (!ziks.has(e[0])) ziks.set(e[0], new Zik(e[0])); return ziks.get(e[0]); };
/* ---------- 控制台：扮演 Zikaron 与各平台，供人在网页上点 */
const says = { youtube: 'www.youtube.com/@', bilibili: 'space.bilibili.com/', github: 'github.com/', x: 'x.com/', pixiv: 'www.pixiv.net/users/' };
const homeOf = a => a.platform === 'web' ? 'https://' + a.handle : 'https://' + says[a.platform] + (['bilibili', 'pixiv'].includes(a.platform) ? a.id : a.handle);
const DO = {
  async fund({ address }) { await fund(address, 500); return {}; },
  async state() { return { identities: Object.entries(scene.zik).map(([n, z]) => ({ key: n, ...z })), accounts: stage.v.accounts.map(a => ({ ...a, home: homeOf(a) })), grants: scene.grants || [], firms: Object.entries(scene.firms || {}).map(([address, f]) => ({ address, ...f })), users: Object.entries(scene.users).map(([n, u]) => ({ key: n, handle: u.handle, name: u.name, words: u.words })), wallets: scene.wallets, busy: queue.size }; },
  async identity({ name }) { const key = 'i' + Date.now().toString(36), z = await new Zik(key).make(); scene.zik[key] = { root: z.root, name }; save(); if (name) await z.name_(name); return { root: z.root }; },
  async link({ root, line }) { await zikOf(root).link(line); return {}; }, async account({ root, platform: p, handle }) { await zikOf(root).account(p.trim(), handle.trim()); return {}; }, async unlink({ root, platform: p, handle }) { await zikOf(root).release(f => f.kind === 'account' && f.platform === p && f.handle === handle); return {}; },
  /* 另一本账：自己的地址，写一条记录，导出记录包；sign 是它给一个身份签的那行同意；give 从这本账发授权 */
  async book({ note = '第一版' }) { const key = 'b' + Date.now().toString(36), z = await new Zik(key).make(); scene.zik[key] = { root: z.root, name: '' }; save(); const f = join(z.dir, 'v1.txt'); writeFileSync(f, note + key); const entry = await z.record(f, note), k = await z.kit(entry, join(z.dir, 'v1.zkit')); return { root: z.root, entry, content: '0x' + sha(readFileSync(f)), kit: readFileSync(k).toString('base64') }; },
  async sign({ root, to, role }) { return { line: (await (z => z.cli('face-consent', '--data', z.data, '--passcode-file', z.pass, '--identity', to, '--role', role))(zikOf(root))).consent }; },
  async give({ root, to, work }) { const z = zikOf(root), t = join(z.dir, 'terms.txt'); writeFileSync(t, '可以改编。\n'); const g = await z.grant({ to, work: work.slice(2), terms: t, scope: '改编' }); return { file: readFileSync(await z.pack(g, join(z.dir, 'g.zkgrant'))).toString('base64') }; },
  async unname({ root, address }) { await zikOf(root).release(f => f.kind === 'key' && f.address === address); return {}; },
  async open({ platform: p, name, handle }) { const n = String(Math.floor(1e8 + Math.random() * 9e8)), a = { platform: p, handle: ['bilibili', 'pixiv'].includes(p) ? n : (handle || 'maker' + n.slice(0, 5)).replace(/^@/, ''), id: p === 'youtube' ? 'UC' + sha(n).slice(0, 22) : n, name: name || '新作者', text: '' }; if (stage.account(p, a.handle)) throw new Error('这个账号名已有人用'); stage.put(a); return { ...a, home: homeOf(a) }; },
  async bio({ platform: p, handle, text }) { const a = stage.account(p, handle); if (!a) throw new Error('没有这个账号'); a.text = text; stage.save(); return {}; },
  async post({ platform: p, handle, text }) { const a = stage.account(p, handle); if (!a) throw new Error('没有这个账号'); const at = Math.floor(Date.now() / 1000), i = p === 'x' ? String(((BigInt(at) * 1000n - 1288834974657n) << 22n) + BigInt(Math.floor(Math.random() * 4e6))) : p === 'youtube' ? sha(text + at).slice(0, 11) : p === 'bilibili' ? 'BV1' + sha(text + at).slice(0, 9) : String(at).slice(1); stage.work({ platform: p, id: i, by: a.handle, title: text, text, at, art: `/art/${i}.svg` }); return { url: { x: `https://x.com/${a.handle}/status/${i}`, youtube: 'https://www.youtube.com/watch?v=' + i, bilibili: `https://www.bilibili.com/video/${i}/`, pixiv: 'https://www.pixiv.net/artworks/' + i }[p] }; },
  /* Eravon：买家恒是乔麦那座金库，卖家按身份找 */
  async pay({ link }) { const [order, receipt] = (await erv('pay', 'qiao', link)).split('\n'); return { order, receipt }; },
  async seller({ root }) { const z = zikOf(root), f = join(WORLD, 'run', 'seller-' + z.name, 'address'), addr = existsSync(f) ? readFileSync(f, 'utf8').trim() : await erv('shop', z.name), sig = JSON.parse(await erv('erv', 'seller', z.name, 'seller-face-consent', '--identity', root)).consent.split(':').at(-1); await z.link(`zikaron-consent:${root}:${addr}:eravon-seller:${sig}`); return { address: addr }; },
  async publish({ root, name, zip }) { if (!/^[\w-]+\.zip$/.test(name)) throw new Error('名字不对'); const z = zikOf(root), f = join(WORLD, 'run', name); if (!existsSync(join(WORLD, 'run', 'seller-' + z.name))) throw new Error('先办好 Eravon 卖家地址'); writeFileSync(f, Buffer.from(zip, 'base64')); return { listed: (await erv('publish', z.name, f)).split('\n').length }; },
  async 'open-case'({ root, receipt }) { return { order: await erv('open', zikOf(root).name, receipt) }; },
  async takedown({ root, link }) { await erv('takedown', zikOf(root).name, link); return {}; },
  async deliver({ root, order }) { const d = join(WORLD, 'run', 'handover'); mkdirSync(d, { recursive: true }); writeFileSync(join(d, 'work.txt'), '样张：代替交付的文件\n'); await erv('deliver', zikOf(root).name, order, d); return {}; },
  async confirm({ order }) { await erv('confirm', 'qiao', order); return {}; },
  async page({ at, type, body, status }) { (stage.v.pages ||= {})[at] = [type || 'text/html; charset=utf-8', body, status]; stage.save(); return {}; },
  async rename({ platform: p, handle, to }) { const a = stage.account(p, handle); if (!a) throw new Error('没有这个账号'); for (const w of stage.v.works) if (w.platform === p && w.by === a.handle) w.by = to; a.handle = to; stage.save(); return {}; },
  async ahead({ days }) { const n = Math.round(days * 86400); scene.ahead += n; save(); await L.rpc('anvil_setTime', Math.floor(Date.now() / 1000) + scene.ahead); await L.settle(1); return (await fetch(SITE + '/api/ahead', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ seconds: n }) })).json(); },
  /* Chelek：公司的股东发出、否决、执行站点写好的提案 */
  async propose({ company, files }) { const c = firmOf(company), F = await import('./firm.mjs'); return { id: await F.post(c.holders[0], company, files) }; },
  async object({ company, id }) { await (await import('./firm.mjs')).object(firmOf(company).holders.at(-1), company, id); return {}; },
  async execute({ company, id }) { const c = firmOf(company), F = await import('./firm.mjs'), p = await F.ask(company, 'proposalOf(uint256)', id.toString(16)), wait = parseInt(p.slice(192, 256), 16) - await L.now(); if (wait > 0) await DO.ahead({ days: (wait + 5) / 86400 }); await F.execute(c.holders[0], company, id); return {}; },
  async found({ name, address }) { const F = await import('./firm.mjs'), a = await F.found(name + Date.now(), [[address, 100]]); (scene.firms ||= {})[a] = { name, holders: [address] }; save(); return { address: a }; },
  async revoke({ grant }) { const g = (scene.grants || []).find(x => x.id === grant); if (!g) throw new Error('没有这份授权'); await zikOf(g.by).revoke(g.id); g.revoked = true; save(); return {}; }
};
const firmOf = a => { const c = scene.firms?.[a]; if (!c) throw new Error('样张里没有这家公司'); return c; };
const queue = new Set(), locks = new Map(); const turn = async (k, f) => { const before = locks.get(k) || Promise.resolve(); let done; locks.set(k, new Promise(r => { done = r; })); await before; queue.add(k); try { return await f(); } finally { queue.delete(k); done(); } };
const room = createServer(async (q, r) => {
  const u = new URL(q.url, 'http://x'), seg = u.pathname.split('/').filter(Boolean); if (q.headers.origin === ZK) r.setHeader('access-control-allow-origin', ZK); try {
    if (q.method === 'POST') { let b = ''; for await (const c of q) b += c; const f = DO[seg[0]]; if (!f) { r.writeHead(404); return r.end('{}'); } const a = b ? JSON.parse(b) : {}; try { const o = await turn(a.root || seg[0], () => f(a)); r.writeHead(200, { 'content-type': 'application/json' }); return r.end(JSON.stringify(o)); } catch (e) { console.error(seg[0], e.message); r.writeHead(422, { 'content-type': 'application/json' }); return r.end(JSON.stringify({ error: { code: 'E_ROOM', message: e.message.slice(0, 300) } })); } }
    if (seg[0] === 'art') { r.writeHead(200, { 'content-type': 'image/svg+xml' }); return r.end(art(seg[1])); }
    const x = seg[0]?.includes('.') && platform(seg[0], '/' + u.pathname.split('/').slice(2).join('/'), u.searchParams); if (!x) { r.writeHead(404, { 'x-not-mine': '1' }); return r.end(); } r.writeHead(x[0], { 'content-type': x[1] }); r.end(x[2]);
  } catch (e) { console.error(e); r.writeHead(500); r.end(); }
});
const kids = []; let going = false; async function stop(c = 0) { if (going) return; going = true; await Promise.all(kids.map(k => k.exitCode !== null ? 0 : new Promise(r => { k.once('exit', r); k.kill('SIGINT'); }))); room.close(); await erv('down').catch(() => { }); process.exit(c); }
process.on('SIGINT', () => stop()); process.on('SIGTERM', () => stop());
console.log('· 测试链'); /* 场景从四个月前搭起，订阅与支持才有月份可看；搭到最后正好是现在 */ scene.ahead ??= -123 * 86400; /* 公司只在点名时搭：COMPANIES=1 */ scene.companies ??= !!process.env.COMPANIES; process.env.AHEAD = String(scene.ahead); await erv('up');
/* 订阅合约：照样编译、照样部署，收款币是测试链上的 USDC */
if (!scene.monthly) { const { execFileSync } = await import('node:child_process'); execFileSync('forge', ['build', '--offline', '--skip', 'test'], { cwd: join(ROOT, 'contracts'), stdio: 'ignore' }); const art = JSON.parse(readFileSync(join(ROOT, 'contracts/out/Monthly.sol/Monthly.json'))), h = await L.rpc('eth_sendTransaction', { from: '0xf39fd6e51aad88f6f4ce6ab8827279cfffb92266', data: art.bytecode.object + L.USDC.slice(2).toLowerCase().padStart(64, '0') }); for (let i = 0; i < 60 && !scene.monthly; i++) { scene.monthly = (await L.rpc('eth_getTransactionReceipt', h))?.contractAddress; await sleep(150); } save(); } room.listen(ROOM_PORT, '127.0.0.1');
scene.users.warden ||= { words: (await K.entropyToWords(await K.newEntropy())).join(' '), handle: 'warden', name: '站长' }; save(); const admin = (await K.keyFromWords(scene.users.warden.words)).address, guild = JSON.parse(readFileSync(join(WORLD, 'run/guild.json'))).guild;
const CF = join(WORLD, 'config.toml'); writeFileSync(CF, `listen = "127.0.0.1:${SITE_PORT}"
origin = "${SITE}"
data = "${join(WORLD, 'data')}"
web = "${join(ROOT, 'web')}"
secret = "${scene.secret ||= sha(await K.newEntropy())}"
sample = true
companies = ${scene.companies}
ahead = ${scene.ahead}
stand_in = "http://127.0.0.1:${ROOM_PORT}"
control = "http://127.0.0.1:${ROOM_PORT}"
admins = ["${admin}"]

[guild]
address = "${typeof guild === 'string' ? guild : guild.address}"
name = "圣山契约行会"
name_en = "The Akhuzan Covenant Guild"
site = "https://akhuzan.xyz"
premium_bps = 250
fee_bps = 500

[[chains]]
id = ${CHAIN}
name = "测试链"
name_en = "Test chain"
rpc = ["${RPC}"]
browser_rpc = ["${RPC}"]
usdc = "${L.USDC}"
confirmations = 3
poll_ms = 700
registry = "${L.ZREG}"
registry_from = 77020000
revocation = "${L.ZREV}"
book = "${L.BOOK}"
book_from = 77020000
monthly = "${scene.monthly}"

[[shops]]
id = ${CHAIN}
name = "测试链"
name_en = "Test chain"
rpc = ["${RPC}"]
browser_rpc = ["${RPC}"]
usdc = "${L.USDC}"
confirmations = 3
from = 77020000

[zikaron]
origin = "${ZK}"
files = "${join(ROOT, 'tools/world/client')}"
reads = ["http://localhost:${ROOM_PORT}"]
`, { mode: 0o600 }); save();
const bin = process.env.BIN || ['release', 'debug'].map(d => join(ROOT, 'target', d, 'nedavah')).find(existsSync); if (!bin) { console.error('请先编译：cargo build --release'); await stop(1); }
const site = spawn(bin, [CF], { stdio: ['ignore', 'inherit', 'inherit'] }); kids.push(site); site.on('exit', c => { if (!going) { console.error('站点停了', c); stop(1); } });
for (let i = 0; i < 80; i++) { if (await fetch(SITE + '/api/config').then(r => r.ok, () => false)) break; await sleep(150); }
if (!scene.done.all) { console.log('· 搭场景'); const t = Date.now(); const { build } = await import('./scene.mjs'); try { await build({ scene, save, site: SITE, L, ahead: days => DO.ahead({ days }) }); scene.done.all = true; save(); console.log(`· 场景搭好，${Math.round((Date.now() - t) / 1000)} 秒`); } catch (e) { console.error('场景没有搭完：', e); if (process.argv.includes('--strict')) await stop(1); } }
console.log(`\n  站点     ${SITE}\n  控制台   ${SITE}/stage\n`);
