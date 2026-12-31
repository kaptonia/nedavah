/* Markdown 变成节点。只认下面这些写法，其余照原样当文字；从不插入 HTML。
   图片写作 ![图注](pic:编号)，编号对应随说明一起来的图片；别处的图片只当链接，读者的地址不外泄。 */
import { el, rich, icon, pname, tick } from './util.js';
const HR = /^ {0,3}([-*_])(?: *\1){2,} *$/, HEAD = /^ {0,3}(#{1,6})\s+(.+?)\s*#*$/, ITEM = /^( *)([-*+]|\d{1,9}[.)])\s+(.*)$/, FENCE = /^ {0,3}```/, QUOTE = /^ {0,3}> ?/, SEP = /^ *\|?(?: *:?-+:? *\|)+ *:?-*:? *$/, PIC = /^!\[([^\]\n]*)\]\(pic:([0-9a-f]{16})\)$/;
export const REF = /!\[([^\]\n]*)\]\(pic:([0-9a-f]{16})\)/g;
export const refs = t => [...new Set([...t.matchAll(REF)].map(m => m[2]))];

/* 一行之内。每种记号从左往右只找一遍收尾，再长的文字也不会慢 */
function inline(t, deep = 0) {
  const out = []; let from = 0, i = 0; const none = new Set(), text = to => { if (to > from) out.push(...rich(t.slice(from, to).replace(/\\([\\`*_{}[\]()#+.!~>|-])/g, '$1'))); };
  const wrap = (mark, tag) => { if (none.has(mark)) return 0; const at = i + mark.length, j = t.indexOf(mark, at + 1); if (j < 0) { none.add(mark); return 0; } if (/\s/.test(t[at]) || /\s/.test(t[j - 1])) return 0; text(i); const s = t.slice(at, j); out.push(el(tag, {}, tag === 'code' ? s : inline(s, deep + 1))); return j + mark.length; };
  while (i < t.length) {
    const c = t[i]; let to = 0;
    if (c === '\\') { i += 2; continue; }
    if (c === '`') to = wrap('`', 'code'); else if (deep < 6) {
      if (c === '*') to = t[i + 1] === '*' ? wrap('**', 'strong') : wrap('*', 'em'); else if (c === '~' && t[i + 1] === '~') to = wrap('~~', 's'); else if (c === '_' && !/[\p{L}\p{N}_]/u.test(t[i - 1] || '') && t[i + 1] !== '_') { const j = t.indexOf('_', i + 1); if (j > 0 && !/[\p{L}\p{N}_]/u.test(t[j + 1] || '')) to = wrap('_', 'em'); }
      else if ((c === '[' || c === '!' && t[i + 1] === '[') && !none.has('](')) {
        const j = t.indexOf('](', i); if (j < 0) none.add(']('); else { const k = t.indexOf(')', j); if (k > 0) { const a = t.slice(i + (c === '!' ? 2 : 1), j), u = t.slice(j + 2, k).trim(); if (!a.includes('[')) { const own = /^\/(?!\/)/.test(u) || u.startsWith(location.origin + '/'), web = /^https?:\/\/[^\s]+$/i.test(u); if (own || web) { text(i); out.push(el('a', { href: own ? u.replace(location.origin, '') : u, ...(own ? {} : { target: '_blank', rel: 'noopener noreferrer nofollow' }) }, c === '!' ? a || u : inline(a || u, 6))); to = k + 1; } } } }
      }
    }
    if (to) { i = from = to; } else i += c === '*' && t[i + 1] === '*' ? 2 : 1;
  }
  text(t.length); return out;
}
const lines = l => l.flatMap((x, i) => i ? [el('br'), ...inline(x)] : inline(x));

/* 平台上的一件：封面、标题、是谁的。按下去原平台 */
/* 外部链接叫什么：看得出文件名的写文件名，别的写网站与路径 */
export const linkName = l => { let u; try { u = new URL(l); } catch { return { name: l, more: null }; } const host = u.host.replace(/^www\./, ''); let path = u.pathname.replace(/\/+$/, ''); try { path = decodeURIComponent(path); } catch { } const last = path.split('/').at(-1); if (/[^.]\.[a-z0-9]{1,8}$/i.test(last)) return { name: last, more: host }; return { name: host, more: path ? (path.length > 44 ? path.slice(0, 43) + '…' : path) : null }; };
export const linkCard = c => el('a', { class: 'xcard' + (['video', 'short', 'live'].includes(c.kind) ? ' film' : ''), href: c.url, target: '_blank', rel: 'noopener noreferrer' }, el('span', { class: 'xpic p-' + c.platform }, icon({ video: 'play', short: 'play', live: 'play', track: 'play', repo: 'branch', gist: 'branch', post: 'chat', artwork: 'image' }[c.kind] || 'link', 30, 1.5), c.thumb && el('img', { src: c.thumb, alt: '', loading: 'lazy', referrerpolicy: 'no-referrer', onerror: e => e.target.remove() }), ['video', 'short', 'live'].includes(c.kind) && el('i', { class: 'playkey' }, icon('play', 24))), el('span', { class: 'xtext' }, el('b', {}, c.title || c.url), el('small', {}, pname(c.platform), c.author && [' · ', el('bdi', {}, c.author), tick(c.root)])));

/* cards：单独成行的链接，站点读过它是什么的，画成卡片 */
export function render(t, pics = [], deep = 0, cards = null) {
  const card = x => cards && Object.hasOwn(cards, x) ? cards[x] : null;
  const by = new Map(pics.map(p => [p.id, p])), L = Array.isArray(t) ? t : t.replace(/\r\n/g, '\n').replace(/\t/g, '    ').split('\n'), out = []; let i = 0;
  const other = x => !x.trim() || HR.test(x) || HEAD.test(x) || FENCE.test(x) || QUOTE.test(x) || ITEM.test(x) || PIC.test(x.trim()) || card(x.trim());
  while (i < L.length) {
    const l = L[i]; let m;
    if (!l.trim()) { i++; continue; }
    if (FENCE.test(l)) { const b = []; for (i++; i < L.length && !FENCE.test(L[i]); i++) b.push(L[i]); i++; out.push(el('pre', {}, el('code', {}, b.join('\n')))); continue; }
    if (card(l.trim())) { out.push(linkCard(card(l.trim()))); i++; continue; }
    if (HR.test(l)) { out.push(el('hr')); i++; continue; }
    if (m = HEAD.exec(l)) { out.push(el('h' + Math.min(m[1].length + 2, 5), {}, inline(m[2]))); i++; continue; }
    if (m = PIC.exec(l.trim())) { const p = by.get(m[2]); if (p) out.push(el('figure', {}, el('img', { src: `/avatars/${p.sha}.jpg`, width: p.w, height: p.h, alt: m[1], loading: 'lazy', decoding: 'async' }), m[1] && el('figcaption', {}, m[1]))); i++; continue; }
    if (QUOTE.test(l) && deep < 5) { const b = []; for (; i < L.length && QUOTE.test(L[i]); i++) b.push(L[i].replace(QUOTE, '')); out.push(el('blockquote', {}, render(b, pics, deep + 1))); continue; }
    if ((m = ITEM.exec(l)) && deep < 5) {
      const pad = m[1].length, num = /\d/.test(m[2]), items = [];
      for (; i < L.length; i++) { const n = ITEM.exec(L[i]); if (n && n[1].length <= pad + 1 && n[1].length >= pad - 1) { if (/\d/.test(n[2]) !== num) break; items.push([n[3]]); } else if (L[i].trim() && /^ {2,}/.test(L[i]) || !L[i].trim() && /^ {2,}\S/.test(L[i + 1] || '')) items.at(-1).push(L[i].replace(/^ {1,4}/, '')); else if (!L[i].trim() && ITEM.exec(L[i + 1] || '')?.[1].length === pad) continue; else break; }
      const s = num ? parseInt(m[2]) : 1; out.push(el(num ? 'ol' : 'ul', num && s !== 1 ? { start: s } : {}, items.map(b => { const k = render(b, pics, deep + 1); return el('li', {}, k[0]?.tagName === 'P' ? [...k[0].childNodes] : k[0], k.slice(1)); }))); continue;
    }
    if (l.includes('|') && SEP.test(L[i + 1] || '')) {
      const cells = x => x.trim().replace(/^\||\|$/g, '').split('|').map(c => c.trim()), h = cells(l), al = cells(L[i + 1]).map(c => /^:-+:$/.test(c) ? 'center' : /-:$/.test(c) ? 'end' : null), b = []; for (i += 2; i < L.length && L[i].includes('|'); i++) b.push(cells(L[i]));
      const tr = (r, tag) => el('tr', {}, h.map((_, k) => el(tag, al[k] ? { style: 'text-align:' + al[k] } : {}, inline(r[k] || '')))); out.push(el('div', { class: 'tbl' }, el('table', {}, el('thead', {}, tr(h, 'th')), el('tbody', {}, b.map(r => tr(r, 'td')))))); continue;
    }
    const b = [l.trim()]; for (i++; i < L.length && !other(L[i]); i++) b.push(L[i].trim()); out.push(el('p', {}, lines(b)));
  }
  return out;
}
