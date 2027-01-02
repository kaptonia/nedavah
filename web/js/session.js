/* 登录、注册、我是谁。 */
import { el, put, api, net, store, sheet, btn, act, errLine, clearErr, field, icon, toast, S, why, menu, closeAll, nowS, clock, pname } from './util.js';
import * as seal from './seal.js';
import { live } from './live.js';
const K = window.AMKeys;
export const conf = JSON.parse(document.getElementById('conf').textContent); window.REHEARSAL = !!conf.rehearsal;
clock.skew = conf.now - Date.now() / 1000; if (Math.abs(clock.skew) < 5) clock.skew = 0;
export const me = { v: null, key: null };
const subs = new Set(); export const onMe = f => { subs.add(f); return () => subs.delete(f); }; const tell = () => subs.forEach(f => f());
export async function load() { if (!net.token) return; try { me.v = await api('/me'); me.key = await seal.kept('msg:' + me.v.address); } catch (e) { if (e.code === 'E_AUTH') drop(); else setTimeout(() => load().then(tell), 4000); } tell(); }
export const refresh = async () => { if (net.token) { me.v = await api('/me'); tell(); } };
function drop() { net.token = null; store.del('token'); me.v = null; me.key = null; live.restart(); tell(); }
net.lost = drop;
export async function signOut() { const a = me.v?.address; await api('/auth/logout', { method: 'POST' }).catch(() => { }); if (a) { await seal.forget('msg:' + a); await seal.forget('acct:' + a); await seal.forget('msgnew:' + a); } drop(); }

async function login(address, kind, sign) {
  const c = await api('/auth/challenge', { method: 'POST', body: { address } }); /* 只签登录这一种字，别的字不签 */ if (!c.message.startsWith(`${location.host} wants you to sign in with your Ethereum account:\n${K.checksum(address)}\n\nSign in to Nedavah.`)) throw Object.assign(new Error(), { say: S.in.odd }); const signature = await sign(c.message), r = await api('/auth/login', { method: 'POST', body: { address, nonce: c.nonce, signature, kind } });
  net.token = r.token; store.set('token', r.token); me.v = r.me; me.key = await seal.kept('msg:' + address); live.restart(); return r;
}
/* 公钥交给站点，由账号签名；只设一次 */
async function setKey(key, mode, sign) { const made = Math.floor(nowS()); await api('/keys', { method: 'POST', body: { key: key.pub, made, signature: await sign(seal.keyText(me.v.address, key.pub, made)), mode } }); await seal.keep('msg:' + me.v.address, key); me.key = key; me.v.messages = mode; tell(); }
async function byWords(words) {
  const k = await K.keyFromWords(words), r = await login(k.address, 'words', m => K.signPersonal(k.priv, m)); await seal.keep('acct:' + k.address, { priv: k.priv });
  const sign = m => K.signPersonal(k.priv, m), key = await seal.keyFromEntropy(k.entropy);
  /* 私信的钥怎么来的，照当初登记的那一种；推出来的与登记的公钥对得上才留 */
  if (!me.v.messages) { await seal.keep('msgnew:' + k.address, key); try { await setKey(key, 'words', sign); await seal.forget('msgnew:' + k.address); } catch (e) { console.error(e); } return r; }
  const cand = me.v.messages === 'words' ? key : me.v.messages === 'wallet' ? await seal.keyFromSignature(await sign(seal.walletText(k.address))) : null, there = cand && (await api('/keys?of=' + k.address)).keys[0]; if (cand && there?.key === cand.pub) { await seal.keep('msg:' + k.address, cand); me.key = cand; } return r;
}
/* 样张控制台换人用 */
export const signInWith = async words => { if (me.v) await signOut(); await byWords(words); tell(); };
/* 本站账号替人签名(给 Zikaron 的那一行)；钱包账号去钱包签 */
export async function signAsMe(text) {
  const a = me.v.address, own = await seal.kept('acct:' + a); if (own) return K.signPersonal(own.priv, text);
  const W = await import('./wallet.js'), w = await pickWallet(); const from = await W.connect(w); if (from !== a) throw Object.assign(new Error(), { say: S.w.otherAccount }); return W.signText(w, from, text);
}
export async function pickWallet() {
  const W = await import('./wallet.js'), ws = await W.wallets(), last = store.get('wallet'); if (!ws.length) throw Object.assign(new Error(), { say: S.w.none }); if (ws.length === 1) return ws[0]; const known = ws.find(w => w.rdns && w.rdns === last); if (known) return known;
  return new Promise((ok, no) => { let done; const s = sheet({ title: S.w.pick, body: el('div', { class: 'opts' }, ws.map(w => walletRow(w, () => { done = 1; store.set('wallet', w.rdns); s.close(); ok(w); }))), onclose: () => done || no(Object.assign(new Error(), { quiet: true })) }); });
}
export const walletRow = (w, go) => el('button', { type: 'button', class: 'opt', 'data-rdns': w.rdns, onclick: go }, w.icon ? el('img', { src: w.icon, alt: '', width: 28, height: 28 }) : icon('wallet', 24), el('b', {}, w.name), icon('go', 18));

/* ---------- 弹层：注册与登录 */
let waiting = null, skipped = false; const gaveUp = () => Object.assign(new Error('closed'), { quiet: true });
/* 等人登录好；关掉弹层就是不办了 */
export const signedIn = () => new Promise((ok, no) => me.v ? ok() : openLogin(ok, () => no(gaveUp())));
/* 登录并且有用户名。刚按过「以后再说」的，不再问第二遍 */
export async function named() { skipped = false; await signedIn(); if (me.v.handle) return; if (!skipped) await new Promise((ok, no) => askHandle(ok, () => no(gaveUp()))); if (!me.v.handle) throw Object.assign(new Error(), { say: S.in.needHandle }); }
const after = p => then => p().then(then, e => { if (!e?.quiet) toast(why(e)); });
export const needLogin = then => me.v ? then() : after(signedIn)(then);
export const needHandle = then => me.v?.handle ? then() : after(named)(then);
export function openLogin(then, off) {
  waiting = then; const s = sheet({ title: S.in.title, onclose: () => { if (waiting === then) { waiting = null; me.v ? then?.() : off?.(); } } }), first = async () => {
    const list = el('div', { class: 'opts' }), ws = el('div', { class: 'opts' });
    put(list, el('button', { type: 'button', class: 'opt', onclick: () => fresh(s, first) }, icon('plus', 22), el('b', {}, S.in.make), el('small', {}, S.in.makeSub), icon('go', 18)), el('button', { type: 'button', class: 'opt', onclick: () => old(s, first) }, icon('key', 22), el('b', {}, S.in.words), icon('go', 18)));
    s.draw({ title: S.in.title, body: [list, el('h3', { class: 'mini' }, S.in.wallet), ws, errLine()] });
    const W = await import('./wallet.js'), all = await W.wallets(); if (!s.box.contains(ws)) return;
    put(ws, all.length ? all.map(w => { const r = walletRow(w, async () => { clearErr(s.box); r.disabled = true; try { const a = await W.connect(w); store.set('wallet', w.rdns); const x = await login(a, 'wallet', m => W.signText(w, a, m)); await done(s, x, w); } catch (e) { fail(s, e); } r.disabled = false; }); return r; }) : [el('p', { class: 'hint' }, S.w.none), location.protocol === 'https:' && el('div', { class: 'links' }, W.inWallet(location.href).map(([n, h]) => el('a', { href: h }, n)))]);
  }; first(); return s;
}
const fail = (s, e) => { if (e?.quiet) return; const x = s.box.querySelector('.err'); if (x) { x.textContent = why(e); x.classList.add('on'); } };
async function done(s, r, w) { tell(); const go = () => { const f = waiting; waiting = null; s.close(); f?.(); }; if (!r.me.handle) handleStep(s, go); else { toast(S.in.hello); go(); } }

async function fresh(s, back) {
  const entropy = await K.newEntropy(), words = await K.entropyToWords(entropy);
  const show = () => s.draw({ title: S.in.make, body: [el('p', { class: 'say' }, S.in.write), el('ol', { class: 'words' }, words.map(w => el('li', {}, w))), el('p', { class: 'hint' }, S.in.writeSub)], foot: [btn(S.back, back), btn(S.in.wrote, quiz)] });
  const quiz = () => {
    const at = []; while (at.length < 3) { const i = Math.floor(Math.random() * 12); if (!at.includes(i)) at.push(i); } at.sort((a, b) => a - b); const inp = at.map(i => el('input', { class: 'inp', autocomplete: 'off', autocapitalize: 'none', spellcheck: 'false', 'data-n': i }));
    s.draw({ title: S.in.check, body: [inp.map((x, k) => field(S.in.nth(at[k] + 1), x)), errLine()], foot: [btn(S.back, show), act(S.in.create, async () => { clearErr(s.box); if (inp.some((x, k) => x.value.trim().toLowerCase() !== words[at[k]])) throw Object.assign(new Error(), { say: S.in.wrongWord }); await done(s, await byWords(words.join(' '))); })] }); inp[0].focus();
  }; show();
}
function old(s, back) { const t = el('textarea', { class: 'ta mono', rows: 3, autocomplete: 'off', autocapitalize: 'none', spellcheck: 'false', autofocus: true }); s.draw({ title: S.in.words, body: [field(S.in.wordsLabel, t), errLine()], foot: [btn(S.back, back), act(S.in.enter, async () => { clearErr(s.box); try { await K.wordsToEntropy(t.value); } catch { throw Object.assign(new Error(), { say: S.in.badWords }); } await done(s, await byWords(t.value)); })] }); t.focus(); }

/* 起名：@handle 与名字 */
export function askHandle(then, off) { let ok = false; const s = sheet({ title: '', onclose: () => { if (!ok) off?.(); } }); handleStep(s, () => { ok = true; s.close(); then?.(); }); }
/* 用户名：没有核验同名平台账号的只是暂用，核验过的人可以认领 */
export function handleInput() {
  const cur = () => me.v?.handle || '', held = () => { const p = me.v?.handleBy; say.textContent = !cur() ? S.in.handleSub : p ? S.in.by(pname(p)) : S.in.loan; if (p) say.classList.add('good'); };
  const say = el('small', { class: 'state' }), h = el('input', { class: 'inp', maxlength: 21, autocomplete: 'off', autocapitalize: 'none', spellcheck: 'false', value: cur(), name: 'handle' }); let t, ok = false;
  const look = () => { const v = h.value.trim().replace(/^@/, '').toLowerCase(); clearTimeout(t); ok = false; say.className = 'state'; if (!v || v === cur()) { if (v) held(); else say.textContent = S.in.handleSub; ok = v === cur(); return; } if (!/^[a-z0-9_]{3,20}$/.test(v) || !/[a-z]/.test(v)) { say.textContent = S.in.handleSub; say.classList.add('bad'); return; } say.textContent = '…'; t = setTimeout(async () => { try { const r = await api('/handles/' + v); if (h.value.trim().replace(/^@/, '').toLowerCase() !== v) return; ok = !r.no; say.textContent = r.no === 'form' ? S.in.handleSub : r.no ? S.in.taken : r.claim ? S.in.claim(pname(r.by)) : r.by ? S.in.sure(pname(r.by)) : S.in.free; say.classList.add(r.no ? 'bad' : 'good'); } catch { say.textContent = ''; } }, 250); };
  const could = el('div', { class: 'chips handles' }), offer = () => { const l = (me.v?.handles || []).filter(x => x !== cur()); could.hidden = !l.length; put(could, el('span', { class: 'k' }, S.in.verified), l.map(x => el('button', { type: 'button', class: 'chip still', onclick: () => { h.value = x; look(); h.focus(); } }, '@' + x))); };
  h.addEventListener('input', look); look(); offer(); return { ok: () => say.classList.contains('bad') ? (h.focus(), false) : true, node: el('div', { class: 'field' }, el('label', { class: 'field' }, el('span', {}, S.in.handle), el('span', { class: 'at' }, h), say), could), again: () => { look(); offer(); }, value: () => h.value.trim().replace(/^@/, '').toLowerCase(), input: h };
}
function handleStep(s, go) {
  const h = handleInput(), n = el('input', { class: 'inp', maxlength: 30, autocomplete: 'off', name: 'name' });
  s.draw({ title: S.in.name, body: [h.node, field(S.in.nick, n), errLine()], foot: [btn(S.later, () => { skipped = true; go(); }), act(S.done, async () => { clearErr(s.box); if (!h.ok()) return; me.v = await api('/me/handle', { method: 'PUT', body: { handle: h.value() } }); if (n.value.trim()) me.v = await api('/me', { method: 'PUT', body: { name: n.value } }); tell(); go(); })] }); h.input.focus();
}

/* ---------- 私信的钥：没有就开启，这台设备没有就取回来 */
export async function needKey() {
  if (me.key) return me.key; const v = me.v;
  if (!v.messages) return new Promise((ok, no) => { let d; const s = sheet({ title: S.key.on, body: [el('p', { class: 'say' }, S.key.onSay), errLine()], foot: [btn(S.cancel, () => s.close()), act(S.key.go, async () => { await start(s); d = 1; s.close(); ok(me.key); })], onclose: () => d || no(Object.assign(new Error(), { quiet: true })) }); });
  if (v.messages === 'words') { const own = await seal.kept('acct:' + v.address); if (own) { await signOut(); } throw Object.assign(new Error(), { say: S.key.again }); }
  return new Promise((ok, no) => { let d; const phrase = v.messages === 'phrase', t = phrase && el('textarea', { class: 'ta mono', rows: 3, autocomplete: 'off', autocapitalize: 'none', spellcheck: 'false' }); const s = sheet({ title: S.key.open, body: [phrase ? field(S.key.phrase, t) : el('p', { class: 'say' }, S.key.openSay), errLine()], foot: [btn(S.cancel, () => s.close()), act(phrase ? S.done : S.key.sign, async () => { clearErr(s.box); let k; if (phrase) { try { k = await seal.keyFromEntropy(await K.wordsToEntropy(t.value)); } catch { throw Object.assign(new Error(), { say: S.in.badWords }); } } else k = await seal.keyFromSignature(await signAsMe(seal.walletText(v.address))); const mine = (await api('/keys?of=' + v.address)).keys[0]; if (mine.key !== k.pub) throw Object.assign(new Error(), { say: S.key.differs }); await seal.keep('msg:' + v.address, k); me.key = k; tell(); d = 1; s.close(); ok(k); })], onclose: () => d || no(Object.assign(new Error(), { quiet: true })) }); });
}
async function start(s) {
  /* 注册时那一步没走完的，接着用当初由助记词得出的那把 */ const half = await seal.kept('msgnew:' + me.v.address); if (half) { await setKey(half, 'words', signAsMe); return seal.forget('msgnew:' + me.v.address); }
  const a = me.v.address, t = seal.walletText(a), one = await signAsMe(t), two = await signAsMe(t);
  if (one === two) return setKey(await seal.keyFromSignature(one), 'wallet', signAsMe);
  /* 这个钱包每次签的不一样，推不出同一把钥：给一组恢复词 */
  const e = await K.newEntropy(), words = await K.entropyToWords(e);
  await new Promise(r => s.draw({ title: S.key.phrase, body: [el('p', { class: 'say' }, S.key.phraseSay), el('ol', { class: 'words' }, words.map(w => el('li', {}, w))), errLine()], foot: [null, btn(S.in.wrote, r)] }));
  await setKey(await seal.keyFromEntropy(e), 'phrase', signAsMe);
}
/* 这台设备上本站账号的助记词熵推不回来，只存私钥；要看助记词得靠当初抄下的那一份 */
export const isAdmin = () => !!me.v?.admin;
