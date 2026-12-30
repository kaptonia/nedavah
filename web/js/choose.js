/* 选择键：样子同输入框，点开是本站自己的单子。用起来像一格输入：读写 value，选过发 change。 */
import { el, put, icon, btn, sheet, menu } from './util.js'; import { S } from './words.js';
import { TREE } from './goods.js';

function key(title, cur, text, open) {
  let v = cur; const b = el('button', { type: 'button', class: 'inp landkey', 'aria-haspopup': 'dialog', 'aria-label': title }), show = () => { const t = text(v); put(b, el('span', { class: t ? '' : 'ph' }, t || S.make.choose), icon('down', 16)); if (title) b.setAttribute('aria-label', title + (t ? ' · ' + t : '')); };
  Object.defineProperty(b, 'value', { get: () => v, set: x => { v = x; show(); } }); b.addEventListener('click', () => open(b, x => { const moved = x !== v; b.value = x; if (moved) b.dispatchEvent(new Event('change', { bubbles: true })); })); show(); return b;
}
/* 几选一。opts：[值, 字] */
export const choice = (title, opts, cur, name) => { if (cur && !opts.some(([v]) => v === cur)) opts = [...opts, [cur, cur]]; const b = key(title, cur || opts[0]?.[0], v => opts.find(o => o[0] === v)?.[1], (at, done) => menu(at, opts.map(([v, t]) => ({ text: t, on: v === at.value, go: () => done(v) })))); if (name) b.name = name; b.setAttribute('aria-haspopup', 'menu'); return b; };

/* 分类两级：一级必选，二级可以不选。写作 books 或 books/toys */
export const catName = c => { if (!c) return ''; const [a] = c.split('/'); return a === 'digital' || !c.includes('/') ? S.cats[c] : `${S.cats[a]} / ${S.cats[c]}`; };
export const catKey = (kind, cur) => { const b = key(S.make.category, cur, catName, (at, done) => pickCat(kind, at.value, done)); b.name = 'category'; return b; };
function pickCat(kind, cur, done) {
  const tree = TREE[kind], tops = Object.keys(tree); let at = cur || (tops.length === 1 ? tops[0] : ''); const left = el('div', { class: 'cattops', role: 'radiogroup', 'aria-label': S.make.category }), right = el('div', { class: 'catsubs', role: 'radiogroup', 'aria-label': S.make.sub });
  const row = (v, t, on, go) => el('button', { type: 'button', class: 'land', role: 'radio', 'data-cat': v, 'aria-checked': String(on), 'aria-pressed': String(on), onclick: go }, el('span', {}, t), icon('check', 15, 2.6)), finish = v => { s.close(); done(v); };
  const draw = () => { const top = at.split('/')[0]; if (tops.length > 1) put(left, tops.map(k => row(k, S.cats[k], k === top, () => { if (k !== top) { at = k; draw(); left.querySelector(`[data-cat=${k}]`).focus({ preventScroll: true }); } }))); put(right, top ? [row(top, S.make.anySub, at === top, () => finish(top)), tree[top].map(x => row(`${top}/${x}`, S.cats[`${top}/${x}`], at === `${top}/${x}`, () => finish(`${top}/${x}`)))] : el('p', { class: 'hint' }, S.make.needCat)); ok.disabled = !at; };
  const ok = btn(S.done, () => finish(at), 'primary'), s = sheet({ title: S.make.category, body: el('div', { class: 'catpick' + (tops.length > 1 ? '' : ' one') }, tops.length > 1 && left, right), foot: [btn(S.cancel, () => s.close()), ok] }); draw();
}
