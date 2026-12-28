/* 端到端加密。站点只见得到公钥、包好的会话钥与密文。
   消息钥：secp256k1，由助记词得出；钱包账号由钱包签名得出，签名每次不同的钱包另给一组恢复词。
   会话钥：32 字节随机，每换一代重新随机，由造它的人签名，用每个成员的公钥各包一份(临时钥 ECDH、HKDF-SHA256、AES-256-GCM)。
   拆开时先验这个签名：站点塞进来的钥没有成员的签名，用不了。
   正文：{b: 正文 JSON, s: 发送人签名} 用会话钥加密，附加数据钉住会话、代、编号与发送人，换到别处解不开。 */
const K = globalThis.AMKeys, sub = crypto.subtle, te = new TextEncoder(), td = new TextDecoder();
const curve = () => K.lib();
export const hex = K.hex, unhex = K.unhex;
export const b64u = b => { let s = ''; for (const x of b) s += String.fromCharCode(x); return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, ''); };
export const unb64u = s => Uint8Array.from(atob(s.replace(/-/g, '+').replace(/_/g, '/')), c => c.charCodeAt(0));
export const random = n => crypto.getRandomValues(new Uint8Array(n));
export const newId = n => hex(random(n));
const sha = async b => new Uint8Array(await sub.digest('SHA-256', typeof b === 'string' ? te.encode(b) : b));
export const shaHex = async b => hex(await sha(b));
async function hkdf(ikm, info, salt = new Uint8Array(0)) { const k = await sub.importKey('raw', ikm, 'HKDF', false, ['deriveBits']); return new Uint8Array(await sub.deriveBits({ name: 'HKDF', hash: 'SHA-256', salt, info: te.encode(info) }, k, 256)); }
const aes = (k, use) => sub.importKey('raw', k, 'AES-GCM', false, [use]);
async function shut(key, plain, aad) { const n = random(12), c = new Uint8Array(await sub.encrypt({ name: 'AES-GCM', iv: n, additionalData: te.encode(aad) }, await aes(key, 'encrypt'), plain)), o = new Uint8Array(12 + c.length); o.set(n); o.set(c, 12); return o; }
async function unlock(key, box, aad) { return new Uint8Array(await sub.decrypt({ name: 'AES-GCM', iv: box.subarray(0, 12), additionalData: te.encode(aad) }, await aes(key, 'decrypt'), box.subarray(12))); }

/* ---------- 消息钥 */
async function toKey(ikm) { for (let i = 0; ; i++) { const k = await hkdf(ikm, 'nedavah.message.key/' + i); try { return await fromPriv(hex(k)); } catch { } } }
export async function fromPriv(h) { const a = await K.fromPriv('0x' + h), s = await curve(); return { priv: h, address: a.address, pub: hex(s.getPublicKey(unhex(h), true)) }; }
export const keyFromEntropy = e => toKey(e);
export async function keyFromSignature(sig) { return toKey(await sha(unhex(sig))); }
export const keyText = (address, key, made) => `Nedavah message key\naddress:${address}\nkey:${key}\nmade:${made}`;
export const walletText = address => `Nedavah private messages\n\nSigning this opens your private messages on this device. It sends no transaction and moves no funds. Sign it only on ${location.host}.\n\naddress:${address}`;
/* 别人的公钥要由他的账号签过名才用，站点换不掉 */
export async function trust(k) {
  const [, a, p] = /^Nedavah message key\naddress:(0x[0-9a-f]{40})\nkey:([0-9a-f]{66})\nmade:\d+$/.exec(k.message) || [];
  if (a !== k.address || p !== k.key || await K.recoverPersonal(k.message, k.signature) !== a) throw new Error('key'); return p;
}
export async function safety(a, b) { const h = hex(await sha([a, b].sort().join('|'))); return h.slice(0, 40).match(/.{4}/g).map(x => String(parseInt(x, 16) % 10000).padStart(4, '0')); }

/* ---------- 会话钥：{ k: 钥, by: 谁造的, s: 他的签名 } */
const ringText = async (talk, epoch, k) => `nedavah.talk.key/1\ntalk:${talk}\nepoch:${epoch}\nkey:${await shaHex(k)}`;
export async function newRing(me, by, talk, epoch) { const k = random(32); return { k, by, s: await K.signPersonal('0x' + me.priv, await ringText(talk, epoch, k)) }; }
export const ringOk = async (r, talk, epoch, keyAddress) => await K.recoverPersonal(await ringText(talk, epoch, r.k), r.s) === keyAddress;
export const packRing = r => ({ k: b64u(r.k), b: r.by, s: r.s });
export const readRing = o => ({ k: unb64u(o.k), by: String(o.b), s: String(o.s) });
export async function wrap(ring, pub, to, talk, epoch) {
  const s = await curve(), e = random(32), ep = s.getPublicKey(e, true), sh = s.getSharedSecret(e, unhex(pub), true).slice(1), k = await hkdf(sh, 'nedavah.box/1', ep), c = await shut(k, te.encode(JSON.stringify(packRing(ring))), `${talk}|${epoch}|${to}`), o = new Uint8Array(33 + c.length);
  o.set(ep); o.set(c, 33); return b64u(o);
}
export async function unwrap(box, me, to, talk, epoch) { const s = await curve(), b = unb64u(box), ep = b.slice(0, 33), k = await hkdf(s.getSharedSecret(unhex(me.priv), ep, true).slice(1), 'nedavah.box/1', ep); return readRing(JSON.parse(td.decode(await unlock(k, b.subarray(33), `${talk}|${epoch}|${to}`)))); }
/* 补齐到 128 的倍数，长短看不出来 */
const pad = t => { const b = te.encode(t), n = Math.ceil((b.length + 1) / 128) * 128, o = new Uint8Array(n).fill(32); o.set(b); return o; };
export const saidText = async (talk, id, from, body) => `nedavah.message/1\ntalk:${talk}\nid:${id}\nfrom:${from}\nbody:${await shaHex(body)}`;
export async function sealBody(key, me, { talk, epoch, id, from }, body) {
  const b = JSON.stringify(body), s = await K.signPersonal('0x' + me.priv, await saidText(talk, id, from, b));
  return b64u(await shut(await hkdf(key, 'nedavah.body/1'), pad(JSON.stringify({ b, s })), `${talk}|${epoch}|${id}|${from}`));
}
/* 解开之后验签名：成员之间谁也冒不了谁 */
export async function openBody(key, senderKeyAddress, { talk, epoch, id, from }, body) {
  const { b, s } = JSON.parse(td.decode(await unlock(await hkdf(key, 'nedavah.body/1'), unb64u(body), `${talk}|${epoch}|${id}|${from}`)));
  if (await K.recoverPersonal(await saidText(talk, id, from, b), s) !== senderKeyAddress) throw new Error('signature');
  return { body: JSON.parse(b), raw: b, sig: s };
}
export async function addressOfPub(pub) { const s = await curve(), P = (s.Point || s.ProjectivePoint).fromHex(pub), b = P.toBytes ? P.toBytes(false) : P.toRawBytes(false); return '0x' + hex(K.keccak256(b.slice(1)).slice(12)); }
export const sealJson = async (key, o, aad) => b64u(await shut(await hkdf(key, 'nedavah.meta/1'), pad(JSON.stringify(o)), aad));
export const openJson = async (key, t, aad) => JSON.parse(td.decode(await unlock(await hkdf(key, 'nedavah.meta/1'), unb64u(t), aad)));
export async function sealFile(bytes) { const k = random(32); return { key: b64u(k), box: await shut(k, bytes, 'nedavah.file/1') }; }
export const openFile = (key, box) => unlock(unb64u(key), box, 'nedavah.file/1');
export const inviteId = async secret => (await shaHex(new Uint8Array([...te.encode('nedavah.invite.id/1'), ...secret]))).slice(0, 20);

/* ---------- 本机存放：用浏览器里取不出来的一把钥加密，存进 IndexedDB */
const db = () => new Promise((r, j) => { const q = indexedDB.open('nedavah', 1); q.onupgradeneeded = () => q.result.createObjectStore('kv'); q.onsuccess = () => r(q.result); q.onerror = () => j(q.error); });
const kv = async (mode, f) => { const d = await db(); try { return await new Promise((r, j) => { const t = d.transaction('kv', mode), q = f(t.objectStore('kv')); t.oncomplete = () => r(q.result); t.onerror = () => j(t.error); }); } finally { d.close(); } };
async function device() { let k = await kv('readonly', s => s.get('device')); if (!k) { k = await sub.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']); await kv('readwrite', s => s.put(k, 'device')); } return k; }
export async function keep(name, o) { const n = random(12), c = await sub.encrypt({ name: 'AES-GCM', iv: n }, await device(), te.encode(JSON.stringify(o))); await kv('readwrite', s => s.put({ n, c }, name)); }
export async function kept(name) { const v = await kv('readonly', s => s.get(name)).catch(() => null); if (!v) return null; try { return JSON.parse(td.decode(await sub.decrypt({ name: 'AES-GCM', iv: v.n }, await device(), v.c))); } catch { return null; } }
export const forget = name => kv('readwrite', s => s.delete(name));
