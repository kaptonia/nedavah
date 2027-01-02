/* 源文件记录：每个版本是创作者账本里的一个条目，由站点读链核验。发布时可以附上，之后随时添加。源文件本身不上传。 */
import { el, put, api, icon, btn, S, why, toast, empty, bones, act, errLine, clearErr, field, sheet, menu, confirm, short, copyKey, full } from './util.js';
import { live } from './live.js';
import { onMe, me } from './session.js';
import { title, go } from './main.js';
import { pick } from './work.js';
import { chainOf, txLink } from './wallet.js';
import { web, to, mine } from './zk.js';

/* 选记录包，再勾选要放的版本，各写一句说明 */
export function chooser(quiet, work) {
  const f = pick({ accept: '.zkit,.zkgrant,.json,.zk1,.entry', many: true, text: S.recs.file }), list = el('div', { class: 'recpick' }), err = el('p', { class: 'hint warnline', role: 'alert' }), on = new Map(); let all = [], sent = [];
  const draw = () => put(list, all.length > 1 && el('div', { class: 'bar' }, el('small', {}, S.recs.picked(on.size, all.length)), btn(on.size === all.length ? S.badge.noneAll : S.badge.all, () => { if (on.size === all.length) on.clear(); else for (const r of all) if (!on.has(r.entry)) on.set(r.entry, r.note || ''); draw(); }, 'ghost sm')), all.map(r => { const yes = on.has(r.entry), i = yes && el('input', { class: 'inp', name: 'label', maxlength: 60, placeholder: S.recs.labelHint, 'aria-label': S.recs.label, value: on.get(r.entry), oninput: e => on.set(r.entry, e.target.value) }); return el('div', { class: 'recone' }, el('button', { type: 'button', class: 'opt', role: 'checkbox', 'aria-checked': String(yes), onclick: () => { yes ? on.delete(r.entry) : on.set(r.entry, r.note || ''); draw(); } }, el('span', { class: 'v' }, el('b', {}, r.note || short(r.content)), el('small', {}, r.ledger && S.recs.ledger(r.ledger) + ' · ', S.recs.entry(r.seq), ' · ', el('span', { class: 'mono' }, short(r.content)))), el('i', { class: 'boxy' }, icon('check', 14, 3))), i); }));
  f.onchange = async () => { put(err); try { sent = await f.bytes(); const r = await api('/records/look', { method: 'POST', body: { files: sent } }); all = r.records; on.clear(); if (all.length === 1) on.set(all[0].entry, all[0].note || ''); } catch (e) { all = []; sent = []; on.clear(); put(err, why(e)); } draw(); };
  return { node: el('div', { class: 'stack' }, f.node, !quiet && el('p', { class: 'hint' }, S.recs.say), web() && (!me.v?.root || mine(me.v.root)) && el('a', { class: 'linkbtn', href: to({ do: 'record', ref: work }), target: '_blank', rel: 'noopener' }, S.recs.web, icon('out', 14)), err, list), get any() { return on.size > 0; }, chosen: () => { if (all.length && !on.size) throw { say: S.recs.none }; return on.size ? { files: sent, entries: all.filter(r => on.has(r.entry)).map(r => ({ entry: r.entry, label: on.get(r.entry) })) } : null; } };
}
export function add(work, done) { const c = chooser(false, work), s = sheet({ title: S.recs.add, body: [c.node, errLine()], foot: [btn(S.cancel, () => s.close()), act(S.add, async () => { clearErr(s.box); const body = c.chosen(); if (!body) throw { say: S.rec.none }; await api(`/works/${work}/records`, { method: 'POST', body }); s.close(); done(); })] }); }

/* 作品页「来历」里的一行 */
export const standing = r => r.ok === r.count ? S.recs.ok : r.ok ? S.recs.some(r.ok, r.count - r.ok) : r.unknown ? S.recs.unknown : S.recs.waiting;

/* ---------- 内页：一页二十条，新的在前 */
export default async function (page, id) {
  const host = el('div', { class: 'wrap subpage slimmer' }); put(page, host); put(host, bones(4)); let v, at = Math.max(1, +new URLSearchParams(location.search).get('page') || 1);
  const draw = async () => { try { v = await api(`/works/${id}/records?page=${at}`); } catch (e) { return put(host, empty(e.status === 404 ? S.err.E_NOT_FOUND : why(e), e.status !== 404 && btn(S.retry, draw))); } at = v.page; paint(); };
  const turn = n => { at = n; history.replaceState(history.state, '', `/w/${id}/records` + (n > 1 ? '?page=' + n : '')); scrollTo(0, 0); draw(); };
  const name = r => { const i = el('input', { class: 'inp', name: 'label', maxlength: 60, value: r.label || '', autofocus: true }), s = sheet({ title: S.recs.rename, body: [field(S.recs.label, i), errLine()], foot: [btn(S.cancel, () => s.close()), act(S.save, async () => { clearErr(s.box); await api(`/works/${id}/records/${r.entry}`, { method: 'PUT', body: { label: i.value } }); s.close(); draw(); })] }); };
  const drop = async r => { if (await confirm({ title: S.recs.drop, text: S.recs.dropSay, yes: S.remove, danger: 1 })) try { await api(`/works/${id}/records/${r.entry}`, { method: 'DELETE' }); draw(); } catch (e) { toast(why(e)); } };
  /* 在浏览器里算出文件的指纹，与各版对照；文件不离开这台设备 */
  const said = el('p', { class: 'note', role: 'status', hidden: true }), file = el('input', { type: 'file', hidden: true });
  file.addEventListener('change', async () => { const f = file.files[0]; file.value = ''; if (!f) return; said.hidden = false; put(said, el('i', { class: 'spin sm' }), S.recs.reading(f.name)); let h; try { h = '0x' + [...new Uint8Array(await crypto.subtle.digest('SHA-256', await f.arrayBuffer()))].map(x => x.toString(16).padStart(2, '0')).join(''); } catch { return put(said, icon('warn', 17), S.recs.tooBig); } const hit = v.prints.filter(p => p[1] === h).map(p => p[0]); put(said, icon(hit.length ? 'check' : 'warn', 17), hit.length ? S.recs.same(f.name, hit.join('、')) : S.recs.differs(f.name)); });
  const row = r => { const c = chainOf(r.chain), l = c && r.tx && txLink(c, r.tx); return el('li', {}, el('i', {}, icon(r.state === 'ok' ? 'seal' : r.state === 'unknown' ? 'warn' : 'clock', 16)), el('div', {}, el('b', {}, S.recs.version(r.n), r.label && el('span', {}, r.label)), el('p', {}, r.state === 'ok' ? el('span', { class: 'good' }, S.recs.ok) : r.state === 'unknown' ? S.recs.unknown : S.recs.waiting, r.at && [' · ', full(r.at)]), el('p', { class: 'fine' }, r.ledger && [el('span', { title: r.ledger.address }, S.recs.ledger(short(r.ledger.address))), ' · '], S.recs.entry(r.seq), ' · ', el('span', { class: 'mono' }, short(r.content)), copyKey(r.content), l && el('a', { href: l, target: '_blank', rel: 'noopener noreferrer' }, S.hist.onChain, icon('out', 13)))), v.mine && el('button', { type: 'button', class: 'iconbtn', 'aria-label': S.more, onclick: e => menu(e.currentTarget, [{ text: S.recs.rename, icon: 'edit', go: () => name(r) }, { text: S.remove, icon: 'trash', danger: 1, go: () => drop(r) }]) }, icon('more'))); };
  const paint = () => {
    title(S.recs.title); put(host, el('header', { class: 'subtop' }, el('a', { class: 'iconbtn', href: '/w/' + id, 'aria-label': S.back }, icon('back')), el('div', {}, el('h1', {}, S.recs.title), el('p', { class: 'hint' }, v.title)), el('span', { class: 'grow' }), v.mine && v.count < v.most && btn([icon('plus', 17), S.add], () => add(id, () => { at = 1; draw(); }), 'sm')),
      v.count ? [el('p', { class: 'hint recmean' }, S.recs.means), v.prints.some(p => p[2]) && el('div', { class: 'keys recheck' }, btn([icon('file', 17), S.recs.check], () => file.click(), 'sm'), file, said), el('ol', { class: 'time vers' }, v.records.map(row)), v.pages > 1 && el('nav', { class: 'pager', 'aria-label': S.recs.title }, btn([icon('back', 16), S.recs.newer], () => turn(at - 1), 'sm', { disabled: at <= 1 }), el('span', {}, S.recs.page(at, v.pages)), btn([S.recs.older, icon('go', 16)], () => turn(at + 1), 'sm', { disabled: at >= v.pages }))] : empty(v.mine ? S.recs.empty : S.recs.empty2));
  };
  await draw(); let t; const off = [live.topic('work:' + id), live.on('work', d => { if (d.id === id) { clearTimeout(t); t = setTimeout(draw, 250); } }), live.on('again', draw), onMe(draw)]; return () => { clearTimeout(t); off.forEach(f => f()); };
}
