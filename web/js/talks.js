/* 会话的数据：列表、钥、解密、发送、换钥。画面在 chat.js。 */
import { api, net, S, why, toast, sheet, el, btn, store, nowS } from './util.js';
import { me, needKey, needHandle } from './session.js';
import { live } from './live.js';
import { badge, go } from './main.js';
import * as seal from './seal.js';
export const T = { list: new Map(), open: new Map(), typing: new Map(), ready: false, sel: null };
const subs = new Set(); export const onTalks = f => { subs.add(f); return () => subs.delete(f); }; const tell = (k, id) => subs.forEach(f => f(k, id));
const pubs = new Map(), mine = () => me.v?.address; export const secret = t => t.kind !== 'room';
export async function pubOf(list) { const ask = list.filter(a => !pubs.has(a)); if (ask.length) for (const k of (await api('/keys?of=' + ask.join(','))).keys) { const p = await seal.trust(k); pubs.set(k.address, { pub: p, addr: await seal.addressOfPub(p) }); } return pubs; }
/* 会话某一代的钥：用我的消息钥打开自己那一份，验过造它的人的签名才留下。
   读旧消息到此为止；要拿它去封新的东西(发送、包给别人、续链接)，走 useRing：每一次都再看造它的人此刻还在不在里面，不认先前存下的结论。
   私聊与小店会话只有两个人、只有一代。 */
const two = t => t.kind === 'dm' || t.kind === 'shop', forged = () => Object.assign(new Error('ring'), { say: S.chat.forged });
async function ringOf(t, e) {
  t.k ||= {}; if (t.k[e]) return t.k[e]; const b = t.keys?.[e]; if (!b || !me.key) return null; const r = await seal.unwrap(b.box, me.key, mine(), t.id, e), p = (await pubOf([r.by])).get(r.by);
  if (!p || !await seal.ringOk(r, t.id, e, p.addr) || two(t) && (e !== 1 || t.members.length !== 2 || !t.members.some(m => m.account === r.by))) throw forged(); return t.k[e] = r;
}
async function useRing(t) { const r = await ringOf(t, t.epoch); if (!r) throw { say: S.chat.locked }; if (t.stale || !t.members.some(m => m.account === r.by && m.state !== 'pending')) throw forged(); return r; }
const keyOf = async (t, e) => (await ringOf(t, e))?.k || null;
/* 解开的内容也是别人写的：只认定下的几种样子，别的不画 */
const str = (x, n) => typeof x === 'string' && x.length <= n, num = x => typeof x === 'number' && Number.isFinite(x) && x > 0 && x < 1e5, inside = h => str(h, 200) && /^\/(w\/[0-9a-f]{16}|a\/0x[0-9a-f]{40}\/shop\/[\w.-]+)$/.test(h);
export function shape(v) {
  if (!v || typeof v !== 'object') throw new Error('shape'); const re = str(v.re, 24) ? { re: v.re } : {}, file = str(v.file, 64) && str(v.key, 64) && str(v.name, 200) && typeof v.size === 'number';
  if ((v.t === undefined || v.t === 'text') && str(v.text, 8000)) return { t: 'text', text: v.text, ...re }; if (v.t === 'react' && re.re && str(v.e, 24)) return { t: 'react', ...re, e: v.e, off: v.off ? 1 : 0 };
  if (v.t === 'image' && file && num(v.w) && num(v.h)) return { t: 'image', file: v.file, key: v.key, name: v.name, type: String(v.type || ''), size: v.size, w: v.w, h: v.h, ...re }; if (v.t === 'file' && file) return { t: 'file', file: v.file, key: v.key, name: v.name, type: String(v.type || ''), size: v.size, ...re };
  if ((v.t === 'item' || v.t === 'work') && inside(v.href) && str(v.title, 300)) return { t: v.t, href: v.href, title: v.title, sub: str(v.sub, 100) ? v.sub : '', thumb: str(v.thumb, 200) && /^\/api\/shop\/images\/[0-9a-f]{64}\.jpg$/.test(v.thumb) ? v.thumb : null }; if (v.t === 'offer' && /^0x[0-9a-f]{40}$/.test(v.root) && /^[0-9a-f]{24}$/.test(v.ref) && str(v.title, 100) && /^\d{1,9}(\.\d{1,6})?$/.test(v.price)) return { t: 'offer', root: v.root, ref: v.ref, title: v.title, price: v.price, ...(v.pack && str(v.pack.file, 64) && str(v.pack.key, 64) && str(v.pack.name, 200) ? { pack: { file: v.pack.file, key: v.pack.key, name: v.pack.name, type: 'application/zip' } } : {}) }; throw new Error('shape');
}
const about = o => ({ title: str(o?.title, 200) ? o.title : '', about: str(o?.about, 2000) ? o.about : '' });
const asking = new Map(), fresh = id => { if (!asking.has(id)) asking.set(id, api('/talks/' + id).catch(() => null).finally(() => setTimeout(() => asking.delete(id), 800))); return asking.get(id); };
async function read(t, m) {
  if (m.gone) return { ...m, gone: true }; try { if (!secret(t)) return { ...m, v: shape(JSON.parse(m.body)), raw: m.body };
    let k = await keyOf(t, m.epoch); if (!k && me.key && !t.keys?.[m.epoch]) { /* 刚换过钥，这份会话还是旧的：取一遍新的再读 */ const n = await fresh(t.id); if (n) { t.keys = n.keys; k = await keyOf(t, m.epoch); } } if (!k) return { ...m, locked: true }; const p = (await pubOf([m.from])).get(m.from), o = await seal.openBody(k, p.addr, { talk: t.id, epoch: m.epoch, id: m.id, from: m.from }, m.body); return { ...m, v: shape(o.body), raw: o.raw, sig: o.sig };
  } catch { return { ...m, bad: true }; }
}
async function dress(t) {
  const old = T.list.get(t.id); if (old) { t.k = old.k; } t.title = null; const others = t.members.filter(m => m.account !== mine());
  if (t.kind === 'room') { try { t.info = about(JSON.parse(t.meta)); } catch { t.info = {}; } } else if (t.kind === 'group' && t.meta) { try { const k = await keyOf(t, t.metaEpoch); if (k) t.info = about(await seal.openJson(k, t.meta, t.id + '|meta')); } catch { } }
  t.other = t.kind === 'dm' || t.kind === 'shop' ? others[0] : null; if (t.last) t.lastRead = await read(t, t.last).catch(() => null); return t;
}
export const label = t => t.kind === 'dm' ? null : t.kind === 'shop' ? (t.me && t.other && t.root === me.v?.root ? null : S.chat.shopOf(t.shop?.name || '')) : t.info?.title || S.chat.group;
export const preview = m => !m ? '' : m.gone ? S.chat.recalled : m.locked ? S.chat.locked : m.bad ? S.chat.bad : m.v.t === 'image' ? S.chat.image : m.v.t === 'file' ? S.chat.fileOf(m.v.name) : m.v.t === 'work' ? S.chat.card(m.v.title) : m.v.t === 'item' ? S.chat.card(m.v.title) : m.v.t === 'offer' ? S.offer.preview(m.v.title) : m.v.t === 'sys' ? '' : (m.v.text || '').replace(/\s+/g, ' ');
function count() { let n = 0; for (const t of T.list.values()) if (!t.me?.hidden && (t.me?.state === 'active' ? !t.me.muted && t.unread : t.me?.state === 'request' ? (t.last ? 1 : 0) : 0)) n += t.me.state === 'active' ? t.unread : 1; badge.set('chat', n); }
let waking = null; export function wake(force) { if (!me.v) return; if (waking && !force) return waking; return waking = (async () => { try { const r = await api('/talks'); const seen = new Set(r.talks.map(t => t.id)); for (const t of r.talks) T.list.set(t.id, await dress(t)); for (const id of T.list.keys()) if (!seen.has(id)) T.list.delete(id); T.ready = true; count(); tell('list'); for (const t of T.list.values()) mend(t); } catch (e) { waking = null; if (e.code !== 'E_AUTH') setTimeout(() => wake(true), 5000); } })(); }
export function reset() { T.list.clear(); T.open.clear(); T.ready = false; waking = null; pubs.clear(); tell('list'); }
export async function reload(id) { try { const t = await api('/talks/' + id); if (!t.me || !['active', 'request', 'pending'].includes(t.me.state)) { if (t.kind !== 'room') T.list.delete(id); else T.list.set(id, await dress(t)); } else T.list.set(id, await dress(t)); } catch (e) { if (e.status === 404) { T.list.delete(id); T.open.delete(id); } else { if (!e.code) console.error(e); return; } } count(); tell('talk', id); const t = T.list.get(id); if (t) { mend(t); again(t); } return t; }
/* 换钥时先到的消息当时打不开：钥到了再读一遍 */
async function again(t) { const r = T.open.get(t.id), l = r?.all.filter(m => m.locked && t.keys?.[m.epoch]) || []; if (!l.length) return; for (const m of l) place(r, await read(t, { ...m, locked: undefined })); fold(r); tell('messages', t.id); }

/* ---------- 读消息 */
export function room(id) { if (!T.open.has(id)) T.open.set(id, { all: [], more: true, busy: null }); return T.open.get(id); }
const fold = r => { r.all.sort((a, b) => a.seq - b.seq); r.reacts = new Map(); for (const m of r.all) if (m.v?.t === 'react') { const k = m.v.re; if (!r.reacts.has(k)) r.reacts.set(k, new Map()); const g = r.reacts.get(k), key = m.from + m.v.e; m.v.off ? g.delete(key) : g.set(key, { from: m.from, e: m.v.e }); } };
export async function older(id, n = 60) { const t = T.list.get(id) || await reload(id), r = room(id); if (!r.more || !t) return; if (r.busy) return r.busy; return r.busy = (async () => { const first = r.all.length ? r.all[0].seq : null, x = await api(`/talks/${id}/messages?limit=${n}` + (first ? '&before=' + first : '')); if (x.people) r.people = { ...r.people, ...x.people }; if (secret(t)) await pubOf([...new Set(x.messages.map(m => m.from))]); const v = await Promise.all(x.messages.map(m => read(t, m))), had = new Set(r.all.map(m => m.id)); r.all = [...v.filter(m => !had.has(m.id)), ...r.all]; r.more = x.more; fold(r); })().finally(() => { r.busy = null; }); }
/* 断线期间漏掉的补上 */
export async function catchUp(id) { const t = T.list.get(id), r = T.open.get(id); if (!t || !r?.all.length) return; const last = r.all.filter(m => m.seq).at(-1)?.seq || 0; for (let a = last; ;) { const x = await api(`/talks/${id}/messages?after=${a}&limit=200`); if (x.people) r.people = { ...r.people, ...x.people }; for (const m of x.messages) place(r, await read(t, m)); if (!x.more) break; a = x.messages.at(-1).seq; } fold(r); tell('messages', id); }
const place = (r, m) => { const i = r.all.findIndex(x => x.id === m.id); if (i >= 0) r.all[i] = { ...m, mineNow: r.all[i].mineNow }; else r.all.push(m); };
live.on('message', async d => {
  let t = T.list.get(d.talk); if (!t) { if (!me.v) { const r = T.open.get(d.talk); if (r) { if (d.by) r.people = { ...r.people, [d.message.from]: d.by }; place(r, await read({ kind: 'room' }, d.message)); fold(r); tell('messages', d.talk); } return; } t = await reload(d.talk); if (!t) return; }
  const m = await read(t, d.message), r = T.open.get(d.talk); if (r && (r.all.length || !r.more)) { if (d.by) r.people = { ...r.people, [m.from]: d.by }; place(r, m); fold(r); } if (!m.quiet && !m.gone && t.me && m.seq > t.seq) { t.seq = m.seq; t.last = d.message; t.lastRead = m; t.lastAt = m.at; t.me.hidden = false; if (m.from !== mine()) t.unread++; } else if (m.gone && t.last?.id === m.id) { t.last = d.message; t.lastRead = m; } T.typing.get(d.talk)?.delete(m.from); count(); tell('messages', d.talk);
});
live.on('talk', d => { if (me.v || T.open.has(d.id)) reload(d.id); }); live.on('again', () => { waking = null; wake(true); for (const id of T.open.keys()) catchUp(id).catch(() => { }); });
live.on('read', d => { const t = T.list.get(d.talk); if (!t) return; if (d.by === mine()) { t.me.read = Math.max(t.me.read, d.seq); if (d.seq >= t.seq) t.unread = 0; count(); } else { const m = t.members.find(x => x.account === d.by); if (m) m.read = Math.max(m.read || 0, d.seq); } tell('read', d.talk); });
live.on('typing', d => { if (!T.typing.has(d.talk)) T.typing.set(d.talk, new Map()); const g = T.typing.get(d.talk); clearTimeout(g.get(d.by)); g.set(d.by, setTimeout(() => { g.delete(d.by); tell('typing', d.talk); }, 6000)); tell('typing', d.talk); });
let readT; export function seen(id) { const t = T.list.get(id); if (!t?.me || t.me.state !== 'active' || t.me.read >= t.seq && !t.unread) return; const top = Math.max(t.seq, ...(T.open.get(id)?.all.slice(-1).map(m => m.seq || 0) || [0])); t.unread = 0; t.me.read = top; count(); clearTimeout(readT); readT = setTimeout(() => api(`/talks/${id}/read`, { method: 'POST', body: { seq: top } }).catch(() => { }), 300); }
let typed = 0; export function typing(id) { if (Date.now() - typed < 3000) return; typed = Date.now(); api(`/talks/${id}/typing`, { method: 'POST' }).catch(() => { }); }

/* ---------- 发。先放上去，成了落定，没成可以重发 */
export async function send(id, body, quiet) {
  const t = T.list.get(id), r = room(id), m = { id: seal.newId(12), from: mine(), at: Math.floor(nowS()), v: body, quiet, sending: true, seq: Number.MAX_SAFE_INTEGER, epoch: t.epoch }; if (!quiet) { r.all.push(m); tell('messages', id); } return deliver(t.id, m);
}
export async function deliver(id, m) {
  m.sending = true; m.failed = null; tell('messages', id);
  try {
    for (let i = 0; ; i++) {
      let t = T.list.get(id), body; if (secret(t)) { await needKey(); if (t.stale) t = await rekey(t); const { k } = await useRing(t); body = await seal.sealBody(k, me.key, { talk: id, epoch: t.epoch, id: m.id, from: m.from }, m.v); } else body = JSON.stringify(m.v);
      try { const x = await api(`/talks/${id}/messages`, { method: 'POST', body: { id: m.id, epoch: t.epoch, body, quiet: !!m.quiet } }); m.seq = x.seq; m.at = x.at; m.epoch = t.epoch; m.sending = false; if (!m.quiet && x.seq > t.seq) { t.seq = x.seq; t.lastAt = x.at; t.lastRead = m; t.last = { id: m.id, seq: x.seq, from: m.from }; t.unread = 0; } const r = room(id); if (!r.all.some(y => y.id === m.id)) r.all.push(m); fold(r); tell('messages', id); return; } catch (e) { if (e.code === 'E_EPOCH' && i < 3) { await reload(id); continue; } throw e; }
    }
  } catch (e) { m.sending = false; m.failed = why(e); tell('messages', id); if (m.quiet) toast(why(e)); }
}
export const dropLocal = (id, m) => { const r = room(id); r.all = r.all.filter(x => x !== m); tell('messages', id); };
export const recall = (id, m) => api(`/talks/${id}/messages/${m.id}`, { method: 'DELETE' });
export const react = (id, m, e) => { const g = room(id).reacts?.get(m.id), on = g?.has(mine() + e); return send(id, { t: 'react', re: m.id, e, ...(on ? { off: 1 } : {}) }, true); };
/* 只加密存好，不发消息 */
export async function putFile(id, bytes) { await needKey(); const { key, box } = await seal.sealFile(bytes), r = await api(`/talks/${id}/files`, { method: 'POST', raw: true, body: box }); return { file: r.file, key }; }
export async function sendFile(id, file, extra = {}) {
  if (file.size > 25 * 1048576 - 64) throw { say: S.chat.tooBig }; const { file: at, key } = await putFile(id, new Uint8Array(await file.arrayBuffer()));
  return send(id, { t: extra.w ? 'image' : 'file', file: at, key, name: file.name.slice(0, 120), type: file.type.slice(0, 80), size: file.size, ...extra });
}
const urls = new Map(); export async function fileUrl(v) { if (urls.has(v.file)) return urls.get(v.file); const b = await seal.openFile(v.key, await api('/files/' + v.file, { raw: 'bytes' })), safe = /^image\/(png|jpe?g|gif|webp|avif)$/.test(v.type) ? v.type : 'application/octet-stream', u = URL.createObjectURL(new Blob([b], { type: safe })); urls.set(v.file, u); return u; }

/* ---------- 换钥：有人离开之后，或管理员主动 */
async function carried(t, list, ring, e, info) { const o = {}; for (const v of list) try { const s = seal.unb64u((await seal.openJson(await keyOf(t, v.epoch), v.hint, t.id + '|invite')).s); o[v.id] = await inviteBoxes(t.id, s, ring, e, info, v.approve); } catch { } return o; }
/* 一个会话同时只换一次：几处一起要换，等的是同一次。别人抢先换好了，就用那一次的 */
const rekeying = new Map(); const rekey = t => { if (!rekeying.has(t.id)) rekeying.set(t.id, rekey1(t).catch(async e => { if (e.code !== 'E_EPOCH' && e.code !== 'E_KEYS') throw e; const n = await dress(await api('/talks/' + t.id)); T.list.set(n.id, n); if (n.stale) throw e; return n; }).finally(() => rekeying.delete(t.id))); return rekeying.get(t.id); };
async function rekey1(t) {
  t = await api('/talks/' + t.id).then(dress); T.list.set(t.id, t); if (!t.stale) return t; const boss = ['owner', 'admin'].includes(t.me.role), who = t.members.filter(m => m.state !== 'pending').map(m => m.account), p = await pubOf(who), e = t.epoch + 1, ring = await seal.newRing(me.key, mine(), t.id, e), k = ring.k, keys = {}; for (const a of who) { if (!p.has(a)) throw { say: S.err.E_NO_KEY }; keys[a] = await seal.wrap(ring, p.get(a).pub, a, t.id, e); }
  const invites = {}, info = t.info || {}; if (boss) Object.assign(invites, await carried(t, (await api(`/talks/${t.id}/invites`)).invites, ring, e, info));
  const x = await api(`/talks/${t.id}/keys`, { method: 'POST', body: { epoch: e, keys, meta: Object.keys(info).length ? await seal.sealJson(k, info, t.id + '|meta') : '', invites } }); const d = await dress(x); T.list.set(t.id, d); tell('talk', t.id); return d;
}
const mending = new Set(), renewed = new Set(); async function links(t) { const id = t.id + t.epoch; if (t.kind !== 'group' || t.stale || !me.key || t.me?.state !== 'active' || !['owner', 'admin'].includes(t.me.role) || renewed.has(id)) return; renewed.add(id); try { const old = (await api(`/talks/${t.id}/invites`)).invites.filter(v => v.epoch !== t.epoch); if (old.length) await api(`/talks/${t.id}/renew`, { method: 'POST', body: { epoch: t.epoch, invites: await carried(t, old, await useRing(t), t.epoch, t.info || {}) } }); } catch { renewed.delete(id); } }
async function mend(t) { links(t); if (!t.stale || !me.key || t.me?.state !== 'active' || !['owner', 'admin'].includes(t.me.role) || mending.has(t.id)) return; mending.add(t.id); try { await rekey(t); } catch { } finally { mending.delete(t.id); } }
async function inviteBoxes(id, secretBytes, ring, epoch, info, approve) { const ik = await seal.sealJson(secretBytes, { title: info.title || '', ...(approve ? {} : { ...seal.packRing(ring), e: epoch }) }, id + '|open'); return { boxes: ik, hint: await seal.sealJson(ring.k, { s: seal.b64u(secretBytes) }, id + '|invite') }; }

/* ---------- 新会话 */
async function make(kind, people, extra = {}) { await needKey(); const id = seal.newId(10), ring = await seal.newRing(me.key, mine(), id, 1), k = ring.k, all = [mine(), ...people.filter(a => a !== mine())], p = await pubOf(all), keys = {}; for (const a of all) { if (!p.has(a)) throw { say: S.err.E_NO_KEY }; keys[a] = await seal.wrap(ring, p.get(a).pub, a, id, 1); } const t = await dress(await api('/talks', { method: 'POST', body: { id, kind, keys, ...extra, ...(extra.info ? { meta: await seal.sealJson(k, extra.info, id + '|meta'), info: undefined } : {}) } })); T.list.set(t.id, t); tell('list'); return t; }
export const write = async a => { try { const had = [...T.list.values()].find(t => t.kind === 'dm' && t.other?.account === a); if (had) { if (had.me.hidden) await api(`/talks/${had.id}/mine`, { method: 'PUT', body: { hidden: false } }); return go('/messages/' + had.id); } const t = await make('dm', [a], { with: a }); go('/messages/' + t.id); } catch (e) { if (!e?.quiet) toast(why(e), 4000); } };
export const writeShop = async (root, seller, item) => { try { const t = [...T.list.values()].find(t => t.kind === 'shop' && t.root === root && t.me.role !== 'owner') || await make('shop', [seller], { with: root }); if (item) store.set('draft.' + t.id, { ...store.get('draft.' + t.id, {}), card: item }); go('/messages/' + t.id); } catch (e) { if (!e?.quiet) toast(why(e), 4000); } };
export const newGroup = (title, about, people) => make('group', people, { info: { title, about } });
export const newRoom = async (title, about) => { const t = await dress(await api('/talks', { method: 'POST', body: { id: seal.newId(10), kind: 'room', meta: JSON.stringify({ title, about }) } })); T.list.set(t.id, t); return t; };
export async function retitle(t, info) { const k = secret(t) && await keyOf(t, t.epoch); await api('/talks/' + t.id, { method: 'PUT', body: { meta: secret(t) ? await seal.sealJson(k, info, t.id + '|meta') : JSON.stringify(info) } }); return reload(t.id); }
export async function addPeople(t, people) { if (t.stale) t = await rekey(t); const k = await useRing(t), p = await pubOf(people), keys = {}; for (const a of people) { if (!p.has(a)) throw { say: S.err.E_NO_KEY }; keys[a] = await seal.wrap(k, p.get(a).pub, a, t.id, t.epoch); } await api(`/talks/${t.id}/members`, { method: 'POST', body: { keys, epoch: t.epoch } }); return reload(t.id); }
export async function admit(t, a) { if (t.kind === 'room') return; if (t.stale) t = await rekey(t); const k = await useRing(t), p = (await pubOf([a])).get(a); await api(`/talks/${t.id}/members/${a}`, { method: 'PUT', body: { admit: true, epoch: t.epoch, box: await seal.wrap(k, p.pub, a, t.id, t.epoch) } }); return reload(t.id); }
export async function kick(t, a) { await api(`/talks/${t.id}/members/${a}`, { method: 'DELETE' }); const n = await reload(t.id); if (n?.stale) await rekey(n); return reload(t.id); }
export async function newInvite(t, { approve, days, uses }) { if (t.stale) t = await rekey(t); const s = seal.random(32), id = await seal.inviteId(s), b = await inviteBoxes(t.id, s, await useRing(t), t.epoch, t.info || {}, approve); await api(`/talks/${t.id}/invites`, { method: 'POST', body: { id, ...b, approve, days, uses } }); return `${location.origin}/join/${id}#${seal.b64u(s)}`; }
export async function inviteLink(t, v) { const s = await seal.openJson(await keyOf(t, v.epoch), v.hint, t.id + '|invite'); return `${location.origin}/join/${v.id}#${s.s}`; }
export async function peek(id, s) { const v = await api('/invites/' + id); try { v.open = await seal.openJson(seal.unb64u(s), v.boxes, v.talk + '|open'); } catch { v.open = null; } return v; }
export async function enter(id, v, secretText) {
  await needKey(); for (let n = 0; ; n++) { let box, epoch; if (!v.approve) { if (!v.open?.k) throw { say: v.waits ? S.join.waits : S.join.broken }; const p = (await pubOf([mine()])).get(mine()); epoch = v.open.e; box = await seal.wrap(seal.readRing(v.open), p.pub, mine(), v.talk, epoch); }
    try { const t = await dress(await api('/invites/' + id, { method: 'POST', body: { box, epoch } })); T.list.set(t.id, t); tell('list'); return t; } catch (e) { /* 打开这一页之后换过钥：重取一遍链接里的 */ if (e.code !== 'E_EPOCH' || n > 1) throw e; v = await peek(id, secretText); } }
}
/* 两个人各自看到的安全码一样，中间就没有人 */
export async function codeOf(t) { const p = await pubOf([mine(), t.other.account]); return seal.safety(p.get(mine()).pub, p.get(t.other.account).pub); }
export { rekey };
