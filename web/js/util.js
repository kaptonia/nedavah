/* 造元素、弹层、提示、请求、时间。用户与外站的文字一律走文字节点。 */
import { S, LANG } from './words.js';
export const $ = (q, at = document) => at.querySelector(q);
const flat = k => k.flat(9).filter(x => x !== null && x !== undefined && x !== false && x !== '');
/* 见过的图重画时当场就有，不再晚一拍闪一下 */
const had = new Set(); document.addEventListener?.('load', e => { if (e.target.tagName === 'IMG') had.add(e.target.getAttribute('src')); }, true);
export function el(tag, a = {}, ...kids) {
  const e = document.createElement(tag); if (tag === 'img') { e.decoding = 'sync'; if (had.has(a?.src)) a = { ...a, loading: null }; }
  for (const [k, v] of Object.entries(a || {})) {
    if (v === null || v === undefined || v === false) continue;
    if (k === 'class') e.className = v; else if (k.startsWith('on')) e.addEventListener(k.slice(2), v); else if (k === 'value') e.value = v; else if (k === 'style') e.style.cssText = v; else e.setAttribute(k, v === true ? '' : v);
  }
  e.append(...flat(kids)); return e;
}
export const add = (host, ...kids) => { host.append(...flat(kids)); return host; };
export const put = (host, ...kids) => { host.replaceChildren(...flat(kids)); return host; };
/* ---------- 换画面：前后一样的地方不动，变了的地方淡过去 */
export const wait = ms => new Promise(r => setTimeout(r, ms)), calm = globalThis.matchMedia?.('(prefers-reduced-motion: reduce)') || { matches: false };
/* 新的当场就位、当场按得到；旧的浮在上面淡掉，按不到。place：换好之后滚到哪里 */
export function swap(old, next, place, way) {
  if (!old || calm.matches || document.hidden || !old.childNodes.length) { old?.remove(); next.classList.remove('soon'); place?.(); return; }
  const b = old.getBoundingClientRect(), pad = getComputedStyle(old).padding, stuck = [...old.querySelectorAll('.side,.gside,.subcard,.cside,.cmain')].map(e => [e, e.getBoundingClientRect().top]);
  old.inert = true; old.classList.add('gone'); Object.assign(old.style, { position: 'fixed', top: b.top + 'px', left: b.left + 'px', width: b.width + 'px', height: b.height + 'px', padding: pad }); next.after(old); next.classList.remove('soon'); place?.();
  /* 跟着滚动停住的几块，浮起来之后仍在原处 */ for (const [e, y] of stuck) { const d = y - e.getBoundingClientRect().top; if (Math.abs(d) > 1) e.style.transform = `translateY(${d}px)`; }
  if (way) { old.classList.add('go-' + way); next.classList.add('come-' + way); setTimeout(() => next.classList.remove('come-' + way), 300); }
  setTimeout(() => old.remove(), way ? 280 : 200);
}
/* 头一屏的图也等一等，至多这么久 */
export const seen = (box, ms = 200) => Promise.race([wait(ms), Promise.all([...box.querySelectorAll('img')].slice(0, 16).filter(i => !i.complete && i.getBoundingClientRect().top < innerHeight).map(i => new Promise(r => { i.addEventListener('load', r, { once: true }); i.addEventListener('error', r, { once: true }); })))]);
/* 同一处换一份内容：新的在后面备好了再换，备得慢就先换上占位 */
export async function renew(old, fill, ms = 450) { const n = old.cloneNode(false); n.classList.add('soon'); old.after(n); const p = fill(n); await Promise.race([p, wait(ms)]); await seen(n, 150); if (n.isConnected) swap(old, n); return p; }
const P = {
  info: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v5M12 8h.01',
  check: 'M5 12.500l4.500 4.500L19 7.500', x: 'M6 6l12 12M18 6L6 18', back: 'M15 5l-7 7 7 7', go: 'M9 5l7 7-7 7', down: 'M6 9l6 6 6-6', up: 'M6 15l6-6 6 6', out: 'M8 16L17 7M9 7h8v8', plus: 'M12 5v14M5 12h14', more: 'M5 12h.01M12 12h.01M19 12h.01', search: 'M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4',
  phone: 'M8 3h8a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM12 7.5v6M9.5 11l2.5 2.5 2.5-2.5M10.5 18h3', home: 'M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6H9v6H5a1 1 0 0 1-1-1z', chat: 'M4 6.500A2.500 2.500 0 0 1 6.500 4h11A2.500 2.500 0 0 1 20 6.500v7a2.500 2.500 0 0 1-2.500 2.500H11l-4.500 4v-4A2.500 2.500 0 0 1 4 13.500z', bell: 'M6 16V11a6 6 0 1 1 12 0v5l1.500 2h-15zM10 20.500h4', me: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4.500 20c1-3.800 4-5.500 7.500-5.500s6.500 1.700 7.500 5.500',
  company: 'M5 20V5.500A1.500 1.500 0 0 1 6.500 4h6A1.500 1.500 0 0 1 14 5.500V20M14 10h3.500A1.500 1.500 0 0 1 19 11.500V20M3.500 20h17M8.500 8h2M8.500 12h2M8.500 16h2',
  play: 'M8.500 5.800v12.400a.8.800 0 0 0 1.200.7l9.800-6.200a.8.800 0 0 0 0-1.400L9.700 5.100a.8.800 0 0 0-1.200.7z', load: 'M12 4v11M7.500 10.500L12 15l4.500-4.500M5 19.500h14',
  swap: 'M8 19V6M4.500 9.500L8 6l3.500 3.500M16 5v13M12.500 14.500L16 18l3.500-3.500',
  scales: 'M12 4v16M8 20h8M5 7h14M5 7l-2.800 6.500a2.900 2.900 0 0 0 5.600 0L5 7M19 7l-2.800 6.500a2.900 2.900 0 0 0 5.600 0L19 7',
  heart: 'M12 20S4 15.200 4 9.300A4.300 4.300 0 0 1 12 7a4.300 4.300 0 0 1 8 2.300C20 15.200 12 20 12 20z', list: 'M9 6.500h11M9 12h11M9 17.500h11M4.500 6.500h.01M4.500 12h.01M4.500 17.500h.01', quote: 'M5 5v14M10 8h10M10 12h10M10 16h6',
  save: 'M7 4h10a1 1 0 0 1 1 1v15l-6-4-6 4V5a1 1 0 0 1 1-1z', copy: 'M9 9h10v11H9zM5 15V4h10', link: 'M10 14a4 4 0 0 0 6 .4l3-3a4 4 0 0 0-5.700-5.700L12 7M14 10a4 4 0 0 0-6-.4l-3 3a4 4 0 0 0 5.700 5.700L12 17', gift: 'M3 14.500c1.500-1.200 3.200-1.200 4.800 0l2 1.400c1 .7 2 .7 3 0l4.200-3.200c1-.7 2.200-.5 2.800.4.6.9.3 2-.5 2.600l-5.600 4.200c-1.500 1.100-3.200 1.200-5 .5L3 18M12.500 9.800a3.200 3.200 0 1 0 0-6.400 3.200 3.200 0 0 0 0 6.400z',
  seal: 'M12 3l2.300 1.700 2.900-.1.800 2.700 2.300 1.700-1 2.700 1 2.700-2.300 1.700-.8 2.700-2.900-.1L12 21l-2.300-1.700-2.900.1-.8-2.700-2.300-1.700 1-2.700-1-2.700L6 7.300l.8-2.700 2.900.1zM8.700 12.200l2.300 2.300 4.300-4.600', clock: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2', warn: 'M12 4l9 16H3zM12 10v4M12 17h.01', lock: 'M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3', send: 'M4 12l16-8-6 16-3-6.500z', clip: 'M8 12.500l6-6a3 3 0 0 1 4.200 4.200l-7.700 7.700a5 5 0 0 1-7-7L10.700 4', smile: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM8.500 14c1.800 2.400 5.200 2.400 7 0M9 9.500h.01M15 9.500h.01',
  reply: 'M9 7l-5 5 5 5M4 12h9a6 6 0 0 1 6 6', trash: 'M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13', flag: 'M6 21V4h11l-2 4 2 4H6', pin: 'M9 4h6l-1 6 3 3H7l3-3zM12 13v7', mute: 'M6 16V11a6 6 0 0 1 9.500-4.900M18 11v5l1.500 2H8M4 4l16 16', people: 'M9 11.500a3.500 3.500 0 1 0 0-7 3.500 3.500 0 0 0 0 7zM2.500 19c.7-3.400 3.300-5 6.500-5s5.800 1.600 6.500 5M16 5a3.500 3.500 0 0 1 0 6.500M18 14.500c2 .7 3.200 2.200 3.500 4.500', folder: 'M4 6.500A1.500 1.500 0 0 1 5.500 5h4l2 2.500h7A1.500 1.500 0 0 1 20 9v8.500a1.500 1.500 0 0 1-1.500 1.500h-13A1.500 1.500 0 0 1 4 17.500z', badge: 'M7.500 4h9A3.500 3.500 0 0 1 20 7.500v9a3.500 3.500 0 0 1-3.500 3.500h-9A3.500 3.500 0 0 1 4 16.500v-9A3.500 3.500 0 0 1 7.500 4zM12 8l1.200 2.600 2.800.300-2.100 1.900.600 2.800L12 14.200l-2.500 1.400.600-2.800L8 10.900l2.800-.300z', shop: 'M4 9l1.500-5h13L20 9M4 9v11h16V9M4 9c0 3 4 3 4 0 0 3 4 3 4 0 0 3 4 3 4 0 0 3 4 3 4 0', tune: 'M4 7h10M18 7h2M4 17h2M10 17h10M16 9.500a2.500 2.500 0 1 0 0-5 2.500 2.500 0 0 0 0 5zM8 19.500a2.500 2.500 0 1 0 0-5 2.500 2.500 0 0 0 0 5z', edit: 'M5 19l1-4L16.500 4.500l3 3L9 18z', file: 'M7 3h7l4 4v14H7zM14 3v4h4', image: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15.500 9.500h.01', branch: 'M7 7a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM7 21a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM17 10a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM7 7v10M17 10c0 4-10 3-10 7', wallet: 'M4 7h15a1 1 0 0 1 1 1v11H5a1 1 0 0 1-1-1zM4 7l12-3v3M16 13.500h.01', scan: 'M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4', book: 'M5 4h12a2 2 0 0 1 2 2v14H7a2 2 0 0 1-2-2zM5 17.500A2 2 0 0 1 7 16h12', refresh: 'M19 6v5h-5M5 18v-5h5M6.500 9A6.500 6.500 0 0 1 18 8l1 3M17.500 15A6.500 6.500 0 0 1 6 16l-1-3', eye: 'M2.500 12S6 5.500 12 5.500 21.500 12 21.500 12 18 18.500 12 18.500 2.500 12 2.500 12zM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z', key: 'M14.500 14a5 5 0 1 0-4.700-3.300L4 16.500V20h3.500v-2.500H10V15l1.300-1.300A5 5 0 0 0 14.500 14zM15.500 8.500h.01'
};
export function icon(n, size = 20, w = 1.8) {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  for (const [k, v] of Object.entries({ viewBox: '0 0 24 24', width: size, height: size, fill: 'none', stroke: 'currentColor', 'stroke-width': n === 'more' ? 2.8 : w, 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true', class: 'ic' })) s.setAttribute(k, v);
  p.setAttribute('d', P[n] || ''); s.append(p); return s;
}
/* ---------- 存在本机的小东西 */
export const store = { get: (k, d) => { try { const v = localStorage.getItem('nd.' + k); return v === null ? d : JSON.parse(v); } catch { return d; } }, set: (k, v) => { try { localStorage.setItem('nd.' + k, JSON.stringify(v)); } catch { } }, del: k => { try { localStorage.removeItem('nd.' + k); } catch { } } };
/* ---------- 请求 */
export class ApiError extends Error { constructor(code, status, message) { super(message || code); this.code = code; this.status = status; } }
export const net = { token: store.get('token', null), lost: () => { } };
export async function api(path, { method = 'GET', body, raw, signal } = {}) {
  const h = {}; if (net.token) h.Authorization = 'Bearer ' + net.token; if (body !== undefined && !raw) h['Content-Type'] = 'application/json';
  let r; try { r = await fetch('/api' + path, { method, headers: h, body: raw ? body : body === undefined ? undefined : JSON.stringify(body), signal }); } catch (e) { if (e.name === 'AbortError') throw e; throw new ApiError('E_NET', 0); }
  if (r.ok) return raw === 'bytes' ? new Uint8Array(await r.arrayBuffer()) : r.json();
  const j = await r.json().catch(() => ({})), c = j.error?.code || 'E_SERVER';
  if (c === 'E_AUTH' && net.token) net.lost();
  throw new ApiError(c, r.status, j.error?.message);
}
export const why = e => (typeof S.err[e?.code] === 'function' ? S.err[e.code](e.message) : S.err[e?.code]) || (e instanceof ApiError ? S.err.E_SERVER : e?.say || S.err.E_SERVER);
/* 图片先在自己的设备上缩小再上传，拍摄地点一类的附带信息也就不出去；读不了的照原样交给站点 */
export async function shrink(f, most = 2560) {
  try { const b = await createImageBitmap(f, { imageOrientation: 'from-image' }), k = Math.min(1, most / Math.max(b.width, b.height)); if (k === 1 && f.size < 4 << 20 && /^image\/(jpeg|png|webp)$/.test(f.type)) return f; const c = Object.assign(document.createElement('canvas'), { width: Math.round(b.width * k), height: Math.round(b.height * k) }), x = c.getContext('2d'); x.fillStyle = '#fff'; x.fillRect(0, 0, c.width, c.height); x.imageSmoothingQuality = 'high'; x.drawImage(b, 0, 0, c.width, c.height); b.close(); return await new Promise(r => c.toBlob(r, 'image/jpeg', .95)) || f; } catch { return f; }
}
/* 列表里用小的一版 */
export const small = u => u?.replace(/^(\/avatars\/[0-9a-f]{64})\.jpg$/, '$1-s.jpg');
/* ---------- 提示与弹层 */
let tt; export function toast(t, ms = 2600) { $('.toast')?.remove(); const e = el('div', { class: 'toast', role: 'status' }, t); document.body.append(e); requestAnimationFrame(() => e.classList.add('on')); clearTimeout(tt); tt = setTimeout(() => { e.classList.remove('on'); setTimeout(() => e.remove(), 250); }, ms); }
/* 开着弹层时，下面的整页按不到、也走不进去 */
const open = [], hush = () => { const a = $('#app'); if (a) a.inert = open.length > 0; open.forEach((s, i) => { s.mask.inert = i < open.length - 1; }); };
/* foot：左边是取消一类，右边是主键 */
const APPED = matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;
export function sheet({ title, body, foot, wide, onclose, plain, full }) {
  full &&= APPED;
  const last = document.activeElement, box = el('div', { class: 'sheet' + (wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true', 'aria-label': typeof title === 'string' ? title : undefined, tabindex: '-1' });
  const mask = el('div', { class: 'mask' }, box); let shut = false;
  const s = { box, mask, close() { if (shut) return; shut = true; open.splice(open.indexOf(s), 1); mask.inert = true; hush(); mask.classList.remove('on'); setTimeout(() => mask.remove(), 220); if (!open.length) document.documentElement.classList.remove('held'); onclose?.(); last?.focus?.(); },
    draw(n) { if (n.title !== undefined) title = n.title; /* 应用里：上面已有关闭键，底下不再放取消 */ if (APPED && n.foot?.[0] && [S.cancel, S.close].includes(n.foot[0].textContent)) n = { ...n, foot: n.foot[1] ? [null, n.foot[1]] : null }; put(box, el('header', {}, el('h2', {}, title), el('button', { class: 'iconbtn', type: 'button', 'aria-label': S.close, onclick: () => s.close() }, icon('x'))), el('div', { class: 'sbody' }, n.body), n.foot && el('footer', {}, el('div', { class: 'fl' }, n.foot[0]), el('div', { class: 'fr' }, n.foot[1]))); box.querySelector('.sbody').scrollTop = 0; /* 应用里：要填写的占一整屏，只是选一选的才从屏底上来 */ if (full || APPED && [...box.querySelectorAll('.inp,.ta,[data-n]')].some(x => !x.closest('details'))) box.classList.add('full'); return s; } };
  mask.addEventListener('pointerdown', e => { if (e.target === mask && !plain) s.close(); });
  s.draw({ body, foot }); document.body.append(mask); document.documentElement.classList.add('held'); open.push(s); hush(); requestAnimationFrame(() => { mask.classList.add('on'); (box.querySelector('[autofocus]') || box).focus({ preventScroll: true }); });
  return s;
}
addEventListener('keydown', e => { if (e.key === 'Escape' && open.length && !e.defaultPrevented) { e.preventDefault(); open.at(-1).close(); } });
export const closeAll = () => [...open].forEach(s => s.close());
export const btn = (t, onclick, c = '', a = {}) => el('button', { type: 'button', class: 'btn ' + c, onclick, ...a }, t);
/* 办事的键：办的时候按不动，出错写在旁边 */
export function act(label, fn, c = 'primary', a = {}) {
  const b = btn(label, async () => { if (b.disabled) return; const kids = [...b.childNodes]; b.disabled = true; b.classList.add('busy'); try { await fn(b); } catch (e) { if (e?.quiet) return; const at = b.closest('.sheet,.panel,.subcard,.subclaim,.ownalgo,.mdform,form,.box')?.querySelector('.err'); if (at) { at.textContent = why(e); at.classList.add('on'); at.scrollIntoView({ block: 'nearest' }); } else toast(why(e), 4000); if (!(e instanceof ApiError) && !e?.say) console.error(e); } finally { if (b.isConnected) { b.disabled = false; b.classList.remove('busy'); if (!b.childNodes.length) b.append(...kids); } } }, c, a); return b;
}
export const errLine = () => el('p', { class: 'err', role: 'alert' });
export const clearErr = at => at.querySelectorAll('.err.on').forEach(e => { e.classList.remove('on'); e.textContent = ''; });
export function confirm({ title, text, yes, danger }) { return new Promise(r => { let ok = false; const s = sheet({ title, body: [el('p', { class: 'say' }, text), errLine()], foot: [btn(S.cancel, () => s.close()), btn(yes, () => { ok = true; s.close(); }, danger ? 'danger' : 'primary')], onclose: () => r(ok) }); }); }
/* 从一枚键下面掉出来的小菜单 */
export function menu(at, items) {
  $('.pop')?.remove(); const m = el('div', { class: 'pop', role: 'menu' }, items.flat().filter(Boolean).map(i => i === '-' ? el('hr') : el('button', { type: 'button', role: 'menuitem', class: (i.danger ? 'danger' : '') + (i.on ? ' on' : ''), onclick: () => { shut(); i.go(); } }, i.icon && icon(i.icon, 18), el('span', {}, i.text), i.on && icon('check', 17))));
  const shut = () => { m.remove(); removeEventListener('pointerdown', off, true); removeEventListener('scroll', off, true); removeEventListener('keydown', key, true); }, off = e => { if (e.type === 'pointerdown' ? !m.contains(e.target) : e.target !== m) shut(); }, key = e => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); shut(); at.focus({ preventScroll: true }); } const d = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (d) { e.preventDefault(); const l = [...m.querySelectorAll('button')]; l[(l.indexOf(document.activeElement) + d + l.length) % l.length].focus(); } };
  if (at.classList.contains('landkey')) { m.style.width = at.offsetWidth + 'px'; m.classList.add('wide'); } document.body.append(m); const r = at.getBoundingClientRect(), w = m.offsetWidth, h = m.offsetHeight; m.style.left = Math.max(10, Math.min(innerWidth - w - 10, r.right - w)) + 'px'; m.style.top = (r.bottom + h + 10 > innerHeight && r.top > h + 10 ? r.top - h - 6 : r.bottom + 6) + 'px';
  setTimeout(() => { addEventListener('pointerdown', off, true); addEventListener('scroll', off, true); addEventListener('keydown', key, true); }); (m.querySelector('.on') || m.querySelector('button'))?.focus({ preventScroll: true });
}
export async function copy(t, b) { try { await navigator.clipboard.writeText(t); } catch { const a = el('textarea', { style: 'position:fixed;opacity:0' }); a.value = t; document.body.append(a); a.select(); document.execCommand('copy'); a.remove(); } if (b) { const o = [...b.childNodes]; put(b, icon('check', 17)); setTimeout(() => put(b, ...o), 1400); } else toast(S.copied); }
/* 演练时不点拉起 Eravon 的键，把链接复制给演练用的那一份。href 是字或现取的函数 */
export const linkKey = href => window.REHEARSAL && el('button', { type: 'button', class: 'btn sm', onclick: e => copy(typeof href === 'function' ? href() : href, e.currentTarget) }, icon('copy', 15), S.copyLink);
export const copyKey = t => el('button', { type: 'button', class: 'iconbtn sm', 'aria-label': S.copy, title: S.copy, onclick: e => { e.preventDefault(); e.stopPropagation(); copy(t, e.currentTarget); } }, icon('copy', 16));
/* ---------- 字与数。时间以站点的钟为准：有人的电脑走不准，样张还会快进 */
export const clock = { skew: 0 }; export const nowS = () => Date.now() / 1000 + clock.skew;
export const short = a => a.slice(0, 6) + '…' + a.slice(-4);
const two = n => String(n).padStart(2, '0');
export const day = t => { const d = new Date(t * 1000); return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`; };
export const utcDay = t => new Date(t * 1000).toISOString().slice(0, 10);
export const hm = t => { const d = new Date(t * 1000); return `${two(d.getHours())}:${two(d.getMinutes())}`; };
export const full = t => day(t) + ' ' + hm(t);
export const published = w => !w.published ? null : w.precision === 'day' ? utcDay(w.published) : full(w.published);
export const ago = t => { const s = nowS() - t; if (s < 60) return S.t.now; if (s < 3600) return S.t.min(Math.floor(s / 60)); if (s < 86400) return S.t.hour(Math.floor(s / 3600)); if (s < 86400 * 7) return S.t.day(Math.floor(s / 86400)); return day(t); };
export const left = s => s >= 86400 ? S.t.days(Math.floor(s / 86400)) : s >= 3600 ? S.t.hours(Math.floor(s / 3600)) : S.t.mins(Math.max(1, Math.floor(s / 60)));
export const usdc = v => { const b = BigInt(v), f = (b % 1000000n).toString().padStart(6, '0').replace(/0+$/, ''); return (b / 1000000n).toLocaleString('en-US') + (f ? '.' + (f.length < 2 ? f + '0' : f) : ''); };
export const units = t => { const m = /^(\d{1,9})(?:\.(\d{1,6}))?$/.exec(String(t).trim()); return m ? BigInt(m[1]) * 1000000n + BigInt((m[2] || '').padEnd(6, '0')) : null; };
export const checksum = a => window.AMKeys.checksum(a);
export const grouped = a => el('span', { class: 'addr mono' }, a.match(/.{1,6}/g).map(x => el('span', {}, x)));
/* 正文里的链接与 @ 可以点 */
export function rich(t) {
  const out = []; let i = 0; const re = /(https?:\/\/[^\s<>"'，。；！？、）】》」』]+)|(^|[^A-Za-z0-9_@])@([a-z0-9_]{3,20})/gi;
  for (let m; (m = re.exec(t));) { out.push(t.slice(i, m.index)); if (m[1]) { let u = m[1].replace(/[),.;:!?]+$/, ''); re.lastIndex = m.index + u.length; const own = u.startsWith(location.origin + '/'); out.push(el('a', { href: own ? u.slice(location.origin.length) : u, ...(own ? {} : { target: '_blank', rel: 'noopener noreferrer nofollow' }) }, u.replace(/^https?:\/\/(www\.)?/, '').slice(0, 60))); } else out.push(m[2], el('a', { href: '/@' + m[3].toLowerCase() }, '@' + m[3])); i = re.lastIndex; }
  out.push(t.slice(i)); return out;
}
/* ---------- 人 */
export const PLATFORM = { youtube: 'YouTube', x: 'X', github: 'GitHub', bilibili: 'Bilibili', substack: 'Substack', soundcloud: 'SoundCloud', pixiv: 'Pixiv', web: S.site, telegram: 'Telegram', wechat: S.wechat };
export const pname = p => PLATFORM[p] || p;
/* 账号的主页。X 与网站的依据是一条帖子、一个文件，不是主页 */
export const homeAt = b => b.platform === 'x' ? 'https://x.com/' + b.handle : b.platform === 'web' ? `https://${b.handle}/` : b.evidence;
export const handleOf = b => b.platform === 'web' ? b.handle : /^UC|^\d+$/.test(b.handle) ? (b.display || b.handle) : '@' + b.handle;
export function avatar(p, size = 40) {
  const name = String(p?.name || p?.handle || (p?.address || p?.root || '').replace(/^0x/, '') || '?'), src = p?.avatar ? (p.avatar.startsWith('http') || p.avatar.startsWith('/') ? p.avatar : '/avatars/' + p.avatar + '.jpg') : null, key = p?.address || p?.root || name, h = [...key].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7) % 6;
  const e = el('span', { class: 'av h' + h, style: `--s:${size}px`, 'aria-hidden': 'true' }, ([...name.trim()][0] || '?').toUpperCase()); if (src) { const i = el('img', { src, alt: '', loading: 'lazy', referrerpolicy: 'no-referrer' }); i.addEventListener('error', () => i.remove()); e.append(i); } return e;
}
export const tick = v => !v ? null : el('span', { class: 'tick', title: S.verified, 'aria-label': S.verified }, icon('seal', 16, 2));
/* 标识：小方块，与圆形的核验标记分开。名字后面只戴一枚；停上去说明是什么，点开是给它的作者 */
export const TONES = Array(8).fill(0);
export function face(b, size = 18) { const t = [...(b.glyph || b.name || '?')].slice(0, 2).join(''), e = el('span', { class: 'bdg t' + b.tone + ([...t].length > 1 && !b.pic ? ' duo' : ''), style: `--b:${size}px`, 'aria-hidden': 'true' }, b.pic ? null : t); if (b.pic) e.append(el('img', { src: `/avatars/${b.pic}.png`, alt: '' })); return e; }
export function wears(c) {
  const b = c?.wears; if (!b || c.off) return null; const a = el('a', { class: 'wear', href: '/a/' + b.root, 'aria-label': [b.name, b.author].filter(Boolean).join(' · ') }, face(b)); let card, t;
  const hide = () => { clearTimeout(t); card?.remove(); card = null; removeEventListener('scroll', hide, true); }, show = now => { clearTimeout(t); t = setTimeout(() => { if (card || !a.isConnected) return; card = el('div', { class: 'bcard', role: 'tooltip' }, face(b, 48), el('div', {}, el('b', {}, b.name), b.words && el('p', {}, b.words), el('small', {}, S.badge.from, b.author || S.someone, icon('seal', 13, 2)))); document.body.append(card); const r = a.getBoundingClientRect(), w = card.offsetWidth, h = card.offsetHeight; card.style.left = Math.max(10, Math.min(innerWidth - w - 10, r.left + r.width / 2 - w / 2)) + 'px'; card.style.top = (r.top > h + 14 ? r.top - h - 8 : r.bottom + 8) + 'px'; addEventListener('scroll', hide, true); const gone = setInterval(() => { if (!card) clearInterval(gone); else if (!a.isConnected) { clearInterval(gone); hide(); } }, 200); }, now ? 0 : 160); };
  a.addEventListener('pointerenter', e => { if (e.pointerType === 'mouse') show(); }); a.addEventListener('pointerleave', hide); a.addEventListener('focus', () => { if (a.matches(':focus-visible')) show(1); }); a.addEventListener('blur', hide); a.addEventListener('click', hide); return a;
}
export const nameOf = c => c?.off ? S.suspended : c?.name || (c?.handle ? '@' + c.handle : c?.address ? short(c.address) : S.someone);
export const linkOf = c => c?.root && c?.verified?.length ? '/a/' + c.root : c?.handle ? '/@' + c.handle : '/@' + (c?.address || '');
export const who = c => el('span', { class: 'who' }, el('a', { href: linkOf(c) }, el('b', {}, el('bdi', {}, nameOf(c))), tick(c?.verified?.length)), wears(c));
export const empty = (t, ...k) => el('div', { class: 'empty' }, el('p', {}, t), k);
export const bones = (n = 3) => el('div', { class: 'bones', 'aria-hidden': 'true' }, Array.from({ length: n }, () => el('div', { class: 'bone' }, el('i'), el('div', {}, el('i'), el('i')))));
export const field = (label, input, hint) => el('label', { class: 'field' }, el('span', {}, label), input, hint && el('small', {}, hint));
export const line = (k, v, more) => el('div', { class: 'row' }, el('span', { class: 'k' }, k), el('span', { class: 'v' }, v), more);
export function toggle(on, change, label) { const b = el('button', { type: 'button', class: 'switch', role: 'switch', 'aria-label': label, 'aria-checked': String(!!on), onclick: async () => { const v = b.getAttribute('aria-checked') !== 'true'; b.setAttribute('aria-checked', String(v)); try { await change(v); } catch (e) { b.setAttribute('aria-checked', String(!v)); toast(why(e)); } } }, el('i')); return b; }
export const seg = (items, cur, pick) => { const w = el('div', { class: 'seg', role: 'tablist' }, items.map(([k, t]) => el('button', { type: 'button', role: 'tab', 'aria-selected': String(k === cur), onclick: e => { for (const b of w.children) b.setAttribute('aria-selected', String(b === e.currentTarget)); pick(k); } }, t))); return w; };
export const b64 = b => { let s = ''; for (let i = 0; i < b.length; i += 8192) s += String.fromCharCode(...b.subarray(i, i + 8192)); return btoa(s); };
export const unb64 = s => Uint8Array.from(atob(s), c => c.charCodeAt(0));
export const isPhone = () => matchMedia('(max-width:760px)').matches;
export { S, LANG };
/* 地址里写明语言：英文界面带 lang=en，中文不带。贴到别处时，那边抓卡片的程序只看得到地址 */
export const spoken = u => { const x = new URL(u, location.href); LANG === 'en' ? x.searchParams.set('lang', 'en') : x.searchParams.delete('lang'); return x.pathname + x.search + x.hash; };
