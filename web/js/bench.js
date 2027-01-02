/* 谁来裁决：Galeed 判官与行会。名字是对方自己写的，所以总带着地址；只有本站同一方的行会不带。 */
import { el, api, icon, btn, S, LANG, short, copyKey, sheet, put, field, errLine, clearErr, act } from './util.js';
import { conf } from './session.js';
export const nameOf = a => (LANG === 'zh' ? a.name : a.nameEn || a.name) || '';
/* 商品包里给它的名字：Eravon 不收空的，也不收超过 40 字的 */
export const label = a => (nameOf(a) || S.bench.kinds[a.kind] + ' ' + short(a.address)).slice(0, 40);
export const ours = () => ({ kind: 'guild', address: conf.guild.address, name: conf.guild.name, nameEn: conf.guild.nameEn, site: conf.guild.site, ours: true, premiumBps: conf.guild.premiumBps, feeBps: conf.guild.feeBps });
/* 各家自己的报价：待命费、败诉时的诉讼费 */
export const fees = a => a.premiumBps === undefined ? null : S.shop.feesV(a.premiumBps / 100, a.feeBps / 100, a.feeLeast);
const who = a => a.ours ? el('a', { href: a.site, target: '_blank', rel: 'noopener noreferrer' }, nameOf(a), icon('out', 13)) : el('span', { class: 'who' }, nameOf(a) || S.bench.kinds[a.kind], ' ', el('span', { class: 'mono' }, short(a.address)), copyKey(a.address));
/* 一行一位：判官或行会、名字、地址 */
export const lines = l => el('ul', { class: 'benchl' }, l.map(a => el('li', {}, el('span', { class: 'tag' }, S.bench.kinds[a.kind]), who(a), fees(a) && el('small', { class: 'under' }, fees(a))))), others = l => l.some(a => !a.ours);
/* 一句话里说：一位就说名字，多位说几位 */
export const said = l => l.length === 1 ? who(l[0]) : el('span', {}, S.bench.count(l.filter(a => a.kind === 'judge').length, l.filter(a => a.kind === 'guild').length));
/* 小店里的那一块：change(新的一组) 存下来 */
export function bench(l, change) {
  const MOST = 8, row = a => el('div', { class: 'row' }, icon('scales', 20), el('div', { class: 'v' }, el('span', { class: 'who' }, nameOf(a) || S.bench.kinds[a.kind], el('span', { class: 'tag' }, S.bench.kinds[a.kind])), el('small', { class: 'under' }, !a.ours && [el('span', { class: 'mono' }, short(a.address)), fees(a) && ' · '], fees(a))), a.ours ? el('a', { class: 'iconbtn sm', href: a.site, target: '_blank', rel: 'noopener noreferrer', 'aria-label': nameOf(a) }, icon('out', 16)) : copyKey(a.address), l.length > 1 && el('button', { type: 'button', class: 'iconbtn sm', 'aria-label': S.remove + ' ' + label(a), onclick: () => change(l.filter(x => x !== a)) }, icon('trash', 17)));
  const add = () => {
    const i = el('input', { class: 'inp mono', name: 'arbiter', placeholder: '0x…', spellcheck: 'false', autocomplete: 'off' }), out = el('div'), own = !l.some(a => a.ours); let found = null, asked = '';
    const pick = async a => { await change([...l, a]); w.close(); };
    const show = () => put(out, found && el('div', { class: 'opts' }, found.map(a => { const had = l.some(x => x.address === a.address); return el('button', { type: 'button', class: 'opt kindopt', disabled: had, 'data-kind': a.kind, onclick: async () => { clearErr(w.box); try { await pick(a); } catch (e) { fail(e); } } }, icon('scales', 22), el('span', { class: 'v' }, el('b', {}, nameOf(a) || S.bench.kinds[a.kind]), el('small', {}, had ? S.bench.had : S.bench.kinds[a.kind] + ' · ' + short(a.address))), icon(had ? 'check' : 'plus', 17)); })));
    const fail = e => { const x = w.box.querySelector('.err'); x.textContent = e.say || S.err[e.code] || S.err.E_SERVER; x.classList.add('on'); };
    const find = async () => { clearErr(w.box); const a = i.value.trim().toLowerCase(); found = null; show(); if (!/^0x[0-9a-f]{40}$/.test(a)) { i.focus(); throw { say: S.bench.bad }; } asked = a; const r = (await api('/arbiters/' + a)).found; if (asked === a) { found = r; show(); } };
    i.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); w.box.querySelector('footer .primary').click(); } }); i.addEventListener('input', () => { if (found) { found = null; show(); } });
    const w = sheet({ title: S.bench.add, body: [el('p', { class: 'say' }, S.bench.addSay), own && el('div', { class: 'opts' }, el('button', { type: 'button', class: 'opt kindopt', 'data-kind': 'ours', onclick: async () => { try { await pick(ours()); } catch (e) { fail(e); } } }, icon('scales', 22), el('span', { class: 'v' }, el('b', {}, nameOf(ours())), el('small', {}, S.sell.ours(nameOf(ours())))), icon('plus', 17))), field(S.bench.address, i), out, errLine()], foot: [btn(S.cancel, () => w.close()), act(S.bench.find, find, 'primary')] }); i.focus();
  };
  return el('section', { class: 'sec' }, el('div', { class: 'bar' }, el('h2', {}, S.sell.guild), l.length < MOST && btn([icon('plus', 17), S.bench.addKey], add, 'sm')), el('p', { class: 'hint' }, S.sell.guildSay), el('div', { class: 'box', id: 'bench' }, l.map(row)), el('p', { class: 'hint' }, [l.some(a => a.ours) && S.sell.ours(nameOf(ours())), S.sell.guildNote].filter(Boolean).join(LANG === 'zh' ? '' : ' ')));
}
