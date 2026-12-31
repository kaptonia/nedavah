/* 外部链接：填一个，按「添加」，核对过才进列表；列表里可以修改、移除、上下移动 */
import { el, put, api, icon, btn, S, why, tick } from './util.js';
import { linkName } from './md.js';

const MOST = 10, apart = v => v.trim().split(/\s+/).filter(Boolean).map(x => /^[a-z][a-z0-9+.-]*:/i.test(x) ? x : 'https://' + x);
/* value 已在列表里的，cards 站点读过的，adding 还没按下「添加」的字；found 读到自己平台上的作品时叫一声 */
export function linkList({ value = [], cards = null, adding = '', changed, found }) {
  let items = [], open = null;
  const list = el('ul', { class: 'linklist' }), count = el('span', { class: 'hint' }), full = el('p', { class: 'hint' }, S.post.linkFull);
  const ask = url => api('/posts/look', { method: 'POST', body: { url, main: true } });
  /* 一个填网址的框和它的键：下面那一行、列表里改的那一行，用的是同一个 */
  const box = ({ v, yes, no, done }) => {
    let busy = null; const l = el('input', { class: 'inp', name: 'link', type: 'url', inputmode: 'url', autocomplete: 'off', placeholder: 'https://', 'aria-label': S.post.link, value: v }), set = v => { l.value = v; put(say); l.removeAttribute('aria-invalid'); ready(); }, say = el('p', { class: 'hint warnline', role: 'alert' }), key = btn(yes, () => run().catch(() => { }));
    const ready = () => { key.disabled = !l.value.trim(); }, wrong = e => { put(say, why(e)); l.setAttribute('aria-invalid', 'true'); };
    const run = () => busy ||= (async () => {
      put(say); l.removeAttribute('aria-invalid'); key.disabled = l.readOnly = true; key.classList.add('busy'); const todo = apart(l.value);
      try { while (todo.length) { await done(todo[0], await ask(todo[0])); todo.shift(); if (todo.length) l.value = todo.join(' '); } l.value = ''; }
      catch (e) { wrong(e); throw e; } finally { busy = null; l.readOnly = false; key.classList.remove('busy'); ready(); room(); changed(); }
    })();
    l.addEventListener('input', () => { put(say); l.removeAttribute('aria-invalid'); ready(); changed(); });
    l.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); if (l.value.trim()) run().then(() => l.isConnected && l.focus(), () => l.focus()); } else if (e.key === 'Escape' && no) { e.stopPropagation(); no(); } });
    /* 一次贴进好几行的，按空格隔开留着，添加时逐个来 */
    l.addEventListener('paste', e => { const all = (e.clipboardData?.getData('text') || '').trim().split(/\s+/); if (all.length > 1 && all.every(x => /^https?:/i.test(x))) { e.preventDefault(); l.value = all.join(' '); l.dispatchEvent(new Event('input', { bubbles: true })); } });
    ready(); return { l, run, set, node: el('div', { class: 'linkbox' }, el('div', { class: 'linkline' }, l, no && btn(S.cancel, no), key), say) };
  };
  const twice = (u, but) => { if (items.some(x => x !== but && x.url === u)) throw { say: S.post.linkTwice }; };
  const take = r => ({ url: r.link, card: r.card || null, bad: null });
  const add = box({ v: adding, yes: S.add, done: (u, r) => { if (items.length >= MOST) throw { code: 'E_LINKS' }; twice(r.link); items.push(take(r)); if (r.card) found?.(r.card); draw(); } });
  const close = at => { open = null; draw(); list.children[at]?.querySelector('[data-do=edit]')?.focus(); };
  const move = (i, to) => { const [x] = items.splice(i, 1); items.splice(to, 0, x); draw(); changed(); const k = list.children[to].querySelectorAll('[data-do=up],[data-do=down]'); (k[to < i ? 0 : 1].disabled ? k[to < i ? 1 : 0] : k[to < i ? 0 : 1]).focus(); };
  const drop = i => { items.splice(i, 1); draw(); changed(); (list.children[Math.min(i, items.length - 1)]?.querySelector('[data-do=drop]') || add.l).focus(); };
  const row = (x, i) => {
    if (open?.x === x) return el('li', { class: 'on' }, open.box.node);
    const c = x.card, n = c ? { name: c.title || c.url, more: null } : linkName(x.url), k = (d, ic, label, f, off) => el('button', { type: 'button', class: 'iconbtn sm', 'data-do': d, 'aria-label': `${label} ${n.name}`, title: label, disabled: off || !!open, onclick: f }, icon(ic, 17));
    return el('li', {}, el('i', { class: c?.thumb ? 'pic' : '' }, icon('link', 18), c?.thumb && el('img', { src: c.thumb, alt: '', referrerpolicy: 'no-referrer', onerror: e => e.target.remove() })),
      el('span', { class: 'what' }, el('a', { href: x.url, title: x.url, target: '_blank', rel: 'noopener noreferrer nofollow' }, n.name), x.bad ? el('small', { class: 'warnline' }, x.bad) : c ? el('small', {}, c.author, tick(c.root)) : n.more && el('small', {}, n.more)),
      el('span', { class: 'do' }, items.length > 1 && [k('up', 'up', S.post.linkUp, () => move(i, i - 1), i === 0), k('down', 'down', S.post.linkDown, () => move(i, i + 1), i === items.length - 1)], k('edit', 'edit', S.edit, () => { open = { x, box: box({ v: x.url, yes: S.save, no: () => close(items.indexOf(x)), done: (u, r) => { const at = items.indexOf(x); twice(r.link, x); items[at] = take(r); close(at); } }) }; draw(); open.box.l.focus(); open.box.l.select(); }), k('drop', 'trash', S.remove, () => drop(i))));
  };
  const draw = () => { if (open && !items.includes(open.x)) open = null; put(list, items.map(row)); list.hidden = !items.length; put(count, items.length ? `${items.length} / ${MOST}` : ''); room(); };
  /* 满了就收起填写的框 */
  function room() { add.node.hidden = items.length >= MOST && !add.l.value.trim(); full.hidden = !add.node.hidden; }
  /* 草稿里的、已发布的，先照网址显示，再逐个问站点它是什么；不能用的写在那一行 */
  const fill = (v, known = cards, words = '') => { items = v.slice(0, MOST).map(url => ({ url, card: known?.[url] || null, bad: null })); open = null; add.set(words); draw(); (async () => { for (const x of items.slice()) { if (x.card) continue; try { const r = await ask(x.url); x.card = r.card || null; } catch (e) { if (e.code === 'E_RATE' || !e.code || !S.err[e.code]) return; x.bad = why(e); } if (!items.includes(x)) continue; if (!open) draw(); } })(); };
  fill(value, cards, adding);
  /* 发布之前：还留在框里的也算数，加不进去就停在那里 */
  const settle = async () => { for (const b of [open?.box, add]) { if (!b?.l.value.trim()) continue; try { await b.run(); } catch { b.l.focus(); b.l.scrollIntoView({ block: 'center' }); throw { quiet: true }; } } };
  return { node: [list, add.node, full], count, value: () => items.map(x => x.url), adding: () => add.l.value.trim(), settle, fill, enter: async u => { if (items.some(x => x.url === u)) return; add.set(u); await add.run().catch(() => { }); } };
}
