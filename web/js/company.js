/* 公司：创作者始终是个人，公司是一部分项目的收款方。以公司名义做的每件事都要它自己的提案通过：
   这里写好提案的文件，成员在 Chelek 里发出，站点从链上读到通过了才照办。 */
import { el, put, api, icon, btn, S, LANG, why, toast, empty, bones, act, errLine, clearErr, field, avatar, tick, wears, short, copyKey, menu, confirm, full, usdc, nameOf as whoIs } from './util.js';
import { cover } from './home.js';
import { me, conf, onMe, openLogin, signedIn, pickWallet, needHandle } from './session.js';
import { live } from './live.js';
import { title, go } from './main.js';
import { priceInput, priceBox, priceIn, canSubscribe } from './sub.js';
import { crowd } from './backers.js';
import { report } from './report.js';
import { zip } from './goods.js';
import { render } from './md.js';
const ADDR = /^0x[0-9a-f]{40}$/, homeOf = a => '/c/' + a;
export const nameOf = c => c?.name || short(c.address || c.root);
/* 名字旁的公司：公司页开了的可以点，没有开的只写地址 */
export const beside = a => { const c = conf.companies && a?.at; if (!c) return null; const t = [el('bdi', {}, nameOf(c)), ' · ', S.co.role[c.role]]; return el('span', { class: 'firm' }, icon('company', 15), c.name ? el('a', { href: homeOf(c.address) }, t) : el('span', {}, t)); };
/* 公司的成员：本人同意了才在这里。公司页一人一张卡片，项目页排成一行，列表里只有头像 */
const sure = p => !!p.root && (p.verified === true || p.verified?.length > 0), homeFor = p => sure(p) ? '/a/' + p.root : '/@' + (p.handle || p.address);
const team = l => el('div', { class: 'mem' }, l.map(p => el('a', { class: 'memc', href: homeFor(p) }, el('div', { class: 'h' }, avatar(p, 48), el('div', {}, el('b', {}, el('bdi', {}, whoIs(p)), tick(sure(p)), wears(p)), p.handle && el('small', {}, '@' + p.handle)), el('span', { class: 'role' }, S.co.role[p.role])), p.bio && el('p', {}, p.bio), p.works?.length > 0 && el('div', { class: 'w' }, p.works.map(w => cover(w))))));
export function crew(c, author) {
  if (!conf.companies || !c) return null; const l = c.members || [], first = l.find(p => p.root === author.root), all = [first || { ...author, role: null }, ...l.filter(p => p !== first)];
  return el('section', { class: 'team' }, el('div', { class: 't' }, icon('company', 17), c.name ? el('a', { href: homeOf(c.address) }, el('bdi', {}, c.name)) : el('span', { class: 'mono' }, short(c.address)), S.co.crewOf), el('div', { class: 'l' }, all.map((p, i) => el('a', { class: 'tm', href: homeFor(p) }, avatar(p, 34), el('span', {}, el('b', {}, el('bdi', {}, whoIs(p)), tick(sure(p))), el('small', {}, [i === 0 && S.proj.by, p.role && S.co.role[p.role]].filter(Boolean).join(' · ')))))));
}
export const heads = c => c?.members?.length ? el('span', { class: 'heads', title: c.members.map(whoIs).join(LANG === 'zh' ? '、' : ', ') }, c.members.slice(0, 5).map(p => avatar(p, 24)), c.members.length > 5 && el('small', {}, '+' + (c.members.length - 5))) : null;
/* 问本人：是否在公司页列出 */
export const answer = (c, listed) => api(`/me/companies/${c}/listed`, { method: 'PUT', body: { listed } });
export const askKeys = (c, done) => el('div', { class: 'keys askk' }, act(S.co.notNow, async () => { await answer(c, false); done(false); }, 'sm'), act(S.co.list, async () => { await answer(c, true); toast(S.co.listedNow); done(true); }, 'primary sm'));
/* 付给公司的钱怎样分 */
export const goes = k => k?.bps ? S.co.goesKept(k.bps / 100, k.cap !== '0' ? usdc(k.cap) : null, k.days) : S.co.goes;
const state = x => x.state === 'posted' ? S.co.st.posted(full(x.deadline)) : x.state === 'due' ? S.co.st.due(full(x.expiry)) : x.state === 'refused' ? S.co.st[x.why] : S.co.st[x.state];
const bad = x => ['objected', 'expired', 'refused'].includes(x.state);
export const actRow = x => el('a', { class: 'row actrow', href: '/acts/' + x.id }, icon(x.state === 'passed' ? 'check' : bad(x) ? 'warn' : 'clock', 20), el('span', { class: 'v' }, el('b', {}, x.title && x.kind.startsWith('project') ? S.co.named(S.co.act[x.kind], x.title) : S.co.act[x.kind]), el('small', {}, nameOf(x.company), ' · ', state(x))), icon('go', 17));
const links = a => el('span', { class: 'ident' }, el('span', { class: 'mono' }, short(a)), copyKey(a), conf.chains[0]?.explorer && el('a', { class: 'iconbtn sm', href: `${conf.chains[0].explorer}/address/${a}`, target: '_blank', rel: 'noopener noreferrer', 'aria-label': S.co.onChain, title: S.co.onChain }, icon('out', 15)));
const listen = (page, topic, draw) => { let t; const off = [live.topic('author:' + topic), live.on('author', d => { if (d.root === topic) { clearTimeout(t); t = setTimeout(draw, 200); } }), live.on('again', draw), onMe(draw)]; return () => { clearTimeout(t); off.forEach(f => f()); }; };

/* ---------- 公司页 */
export default async function (page, addr) {
  const over = el('div', { class: 'mainc' }), side = el('aside', { class: 'side' }), host = el('div', { class: 'wrap two' }, over, side); put(page, host); put(over, bones(3)); let c;
  const [{ keys, supportFirm }, { subscribeFirm }, { projectRow }, { owingRow }] = await Promise.all([import('./pay.js'), import('./sub.js'), import('./projects.js'), import('./collect.js')]);
  const draw = async () => { try { c = await api('/companies/' + addr); } catch (e) { put(side); return put(over, empty(why(e), btn(S.retry, draw))); } paint(); };
  const paint = () => {
    if (c.hidden) { put(side); title(''); return put(over, empty(S.work.hidden(S.rule[c.hidden]))); }
    if (!c.name) { put(side); title(S.co.company); return put(over, empty(c.real ? c.over ? S.co.over : S.co.noPage : S.err.E_NO_COMPANY, c.real && !c.over && el('a', { class: 'btn primary', href: homeOf(addr) + '/edit' }, S.co.openPage))); }
    title(c.name); const more = [{ text: S.share, icon: 'link', go: () => navigator.clipboard.writeText(location.href).then(() => toast(S.copied)) }, c.open && !c.over && { text: S.co.proposals, icon: 'file', go: () => go(homeOf(addr) + '/proposals') }, !c.member && { text: S.report, icon: 'flag', danger: 1, go: () => report('company', addr) }];
    put(over, el('section', { class: 'ahead' }, avatar({ name: c.name, root: addr }, 84), el('div', {}, el('h1', {}, el('bdi', {}, c.name)), el('p', { class: 'sub firm' }, icon('company', 15), S.co.company, ' ', links(addr)), c.about && el('p', { class: 'bio ptext' }, c.about)), el('button', { type: 'button', class: 'iconbtn', 'aria-label': S.more, onclick: e => menu(e.currentTarget, more) }, icon('more'))),
      c.members.length > 0 && el('section', { class: 'sec' }, el('h2', {}, S.co.members), team(c.members)),
      el('section', { class: 'sec' }, el('h2', {}, S.co.projects), c.projects.length ? el('div', { class: 'list' }, c.projects.map(p => projectRow(p, true))) : el('p', { class: 'quietline' }, S.proj.none2)),
      el('section', { class: 'sec' }, el('h2', {}, S.author.supporters), crowd(c.supporters, S.author.noNames)));
    const take = el('div', { class: 'row flat', hidden: true }); if (c.member && c.state === 'open' && canSubscribe()) owingRow(take, addr);
    put(side, el('section', { class: 'panel plain firmpay' }, c.state === 'open' ? [keys(c.price, () => supportFirm(addr), () => subscribeFirm(addr)), el('p', { class: 'hint' }, goes(c.retention))] : el('p', { class: 'note' }, c.over ? S.co.over : S.co.closed), take));
  };
  await draw(); return listen(page, addr, draw);
}

/* ---------- 名称、简介与订阅价：开通公司页或修改它 */
export const pageForm = (v = {}) => {
  const n = el('input', { class: 'inp', name: 'company-name', maxlength: 40, value: v.name || '' }), b = el('textarea', { class: 'ta', name: 'company-about', rows: 3, maxlength: 1000 }, v.about || ''), p = priceInput(v.price);
  return { parts: [el('section', {}, el('h2', {}, S.co.name), n), el('section', {}, el('h2', {}, S.co.about), b), canSubscribe() && el('section', {}, el('h2', {}, S.sub.priceOf), priceBox(p), el('p', { class: 'hint' }, S.co.priceNote))], read() { if (!n.value.trim()) { n.focus(); throw { say: S.co.needName }; } return { name: n.value, about: b.value, price: priceIn(p) }; } };
};
export async function form(page, addr) {
  const host = el('div', { class: 'wrap subpage slimmer' }); put(page, host); put(host, bones(3)); let c; try { c = await api('/companies/' + addr); } catch (e) { return put(host, empty(why(e))); }
  if (!c.real || c.over || c.state === 'closed') return put(host, empty(c.real ? c.over ? S.co.over : S.co.closed : S.err.E_NO_COMPANY)); const old = !!c.name, f = pageForm(c); title(old ? S.co.act['company.edit'] : S.co.openPage);
  put(host, el('header', { class: 'subtop' }, el('a', { class: 'iconbtn', href: homeOf(addr) + (old ? '/proposals' : ''), 'aria-label': S.back }, icon('back')), el('div', {}, el('h1', {}, old ? S.co.act['company.edit'] : S.co.openPage), el('p', { class: 'hint' }, S.co.lede))), el('div', { class: 'subcard still formy' }, el('section', {}, el('h2', {}, S.co.address), links(addr)), f.parts, errLine(), act(S.co.make, async () => { clearErr(host); const v = f.read(); await signedIn(); go('/acts/' + (await api(`/companies/${addr}/acts`, { method: 'POST', body: { kind: old ? 'company.edit' : 'company.open', lang: LANG, ...v } })).id); }, 'primary lg full')));
}

/* ---------- 可以发的提案 */
export async function proposals(page, addr) {
  const host = el('div', { class: 'wrap subpage slimmer' }); put(page, host); put(host, bones(3));
  const make = async (kind, project) => { await signedIn(); go('/acts/' + (await api(`/companies/${addr}/acts`, { method: 'POST', body: { kind, project, lang: LANG } })).id); };
  const ask = (kind, project, t) => async () => { if (await confirm({ title: S.co.act[kind], text: S.co.sure[kind](t), yes: S.co.make })) try { await make(kind, project); } catch (e) { if (!e?.quiet) toast(why(e)); } };
  const draw = async () => {
    let c, mine; try { [c, mine] = await Promise.all([api('/companies/' + addr), me.v ? api('/me/companies') : { acts: [] }]); } catch (e) { return put(host, empty(why(e), btn(S.retry, draw))); } if (!c.name || !c.open) return put(host, empty(S.co.noPage)); title(S.co.proposals);
    const opt = (ic, t, f) => el('button', { type: 'button', class: 'row', onclick: f }, icon(ic, 20), el('span', { class: 'v' }, t), icon('go', 17)), acts = mine.acts.filter(x => x.company.address === addr), l = c.projects.filter(p => ['on', 'done'].includes(p.stage));
    put(host, el('header', { class: 'subtop' }, el('a', { class: 'iconbtn', href: homeOf(addr), 'aria-label': S.back }, icon('back')), el('div', {}, el('h1', {}, S.co.proposals), el('p', { class: 'hint' }, S.co.lede))),
      el('div', { class: 'stack' }, el('div', { class: 'box' }, opt('edit', S.co.act['company.edit'], () => go(homeOf(addr) + '/edit')), canSubscribe() && opt('clock', S.co.act['subs.end'], ask('subs.end')), opt('x', S.co.act['company.close'], ask('company.close'))),
        l.length ? [el('h3', { class: 'mini' }, S.co.projects), el('div', { class: 'box' }, l.map(p => el('div', { class: 'row' }, icon('folder', 20), el('span', { class: 'v' }, p.title), p.stage === 'on' && el('a', { class: 'btn sm', href: `/p/${p.id}/edit?by=company` }, S.edit), btn(S.co.endIt, ask('project.end', p.id, p.title), 'sm'))))] : null,
        acts.length ? [el('h3', { class: 'mini' }, S.co.mineActs), el('div', { class: 'box' }, acts.map(actRow))] : null));
  };
  await draw(); return listen(page, addr, draw);
}

/* ---------- 一份提案走到哪一步 */
export async function one(page, id) {
  const host = el('div', { class: 'wrap subpage slimmer' }); put(page, host); put(host, bones(3)); let x, off = [];
  const save = () => { const z = zip(x.files.map(f => ({ name: f.name, data: new TextEncoder().encode(f.text) }))), u = URL.createObjectURL(new Blob([z], { type: 'application/zip' })); el('a', { href: u, download: `nedavah-${id.slice(0, 8)}.zip` }).click(); setTimeout(() => URL.revokeObjectURL(u), 5000); };
  const draw = async () => {
    if (!me.v) return put(host, empty(S.me.login, btn(S.in.go, () => openLogin(), 'primary'))); try { x = await api('/acts/' + id); } catch (e) { return put(host, empty(e.status === 404 ? S.co.noAct : why(e), e.status !== 404 && btn(S.retry, draw))); }
    const back = x.project ? '/p/' + x.project.id : homeOf(x.company.address), at = { written: 0, posted: 2, due: 3, passed: 5 }[x.state], note = JSON.parse(x.files[0].text).note_md; title(S.co.act[x.kind]);
    const step = (n, t, ...k) => el('li', { class: at > n ? 'ok' : at === n ? 'now' : '' }, el('i', {}, at > n ? icon('check', 14, 2.8) : n + 1), el('div', {}, el('b', {}, t), k));
    const again = x.project && x.kind === 'project.open' ? `/p/${x.project.id}/edit` : x.kind === 'company.open' ? homeOf(x.company.address) + '/edit' : homeOf(x.company.address) + '/proposals';
    put(host, el('header', { class: 'subtop' }, el('a', { class: 'iconbtn', href: back, 'aria-label': S.back }, icon('back')), el('div', {}, el('h1', {}, S.co.act[x.kind]), el('p', { class: 'hint' }, nameOf(x.company), x.proposal !== null && ' · ' + S.co.no(x.proposal)))),
      bad(x) ? el('div', { class: 'subcard still' }, el('p', { class: 'note' }, icon('warn', 18), state(x)), el('div', { class: 'keys mid' }, el('a', { class: 'btn primary', href: again }, S.co.again))) :
        el('div', { class: 'subcard still' }, el('ol', { class: 'substeps way' }, step(0, S.co.s1, at === 0 && [el('p', { class: 'hint' }, S.co.s1say), btn([icon('load', 17), S.co.download], save, 'primary')]), step(1, S.co.s2, at === 0 && el('p', { class: 'hint' }, S.co.s2say)), step(2, S.co.s3, at === 2 && el('p', { class: 'hint' }, S.co.st.posted(full(x.deadline)))), step(3, S.co.s4, at === 3 && el('p', { class: 'hint' }, S.co.st.due(full(x.expiry)))), step(4, S.co.s5[x.kind])), at > 0 && at < 4 && btn([icon('load', 17), S.co.download], save, 'ghost sm'), at === 5 && el('div', { class: 'keys mid' }, el('a', { class: 'btn primary', href: back }, S.co.see)), conf.sample && at < 4 && el('div', { class: 'keys mid' }, [at === 0 && ['propose', S.stage.propose, { files: x.files }], at === 2 && ['object', S.stage.object, {}], at >= 2 && ['execute', S.stage.execute, {}]].filter(Boolean).map(([k, t, o]) => act(t, async () => { try { await api('/sample/' + k, { method: 'POST', body: { company: x.company.address, id: x.proposal, ...o } }); } catch (e) { throw { say: e.message }; } }, 'ghost sm')))),
      el('section', { class: 'sec said' }, el('h2', {}, S.co.said), el('div', { class: 'md' }, render(note))));
  };
  await draw(); off.push(live.on('act', d => d.id === id && draw()), live.on('again', draw), onMe(draw)); return () => { off.forEach(f => f()); };
}

/* ---------- 我的公司：名字旁显示哪一家 */
export async function mine(host) {
  const box = el('div', { class: 'stack' }); host.append(box); put(box, bones(2));
  const draw = async () => {
    let v; try { v = await api('/me/companies'); } catch (e) { return put(box, empty(why(e), btn(S.retry, draw))); }
    const i = el('input', { class: 'inp mono', placeholder: '0x…', spellcheck: 'false', name: 'company' }), pick = async a => { try { await api('/me/companies', { method: 'PUT', body: { company: a } }); draw(); } catch (e) { toast(why(e)); } };
    const again = p => async () => { try { await p(); draw(); } catch (e) { toast(why(e)); } }, live2 = c => c.state === 'ok', asks = v.companies.filter(c => live2(c) && c.listed === null), rest = v.companies.filter(c => !asks.includes(c));
    const ask = c => el('section', { class: 'panel seatask' }, el('b', {}, S.co.askList(nameOf(c), S.co.role[c.role])), el('p', { class: 'hint' }, S.co.askSay), errLine(), askKeys(c.address, draw));
    const row = c => el('div', { class: 'row actrow' }, icon('company', 20), el('span', { class: 'v' }, c.open ? el('a', { href: homeOf(c.address) }, el('b', {}, c.name)) : el('b', { class: 'mono' }, short(c.address)), el('small', {}, live2(c) ? [S.co.role[c.role], c.listed ? S.co.listed : S.co.unlisted, c.shown && S.co.shown].filter(Boolean).join(' · ') : S.co.gone)), el('button', { type: 'button', class: 'iconbtn', 'aria-label': S.more, onclick: e => menu(e.currentTarget, [live2(c) && { text: c.listed ? S.co.unlist : S.co.listHere, icon: 'people', go: again(() => answer(c.address, !c.listed)) }, live2(c) && { text: c.shown ? S.co.hide : S.co.show, icon: 'me', go: () => pick(c.shown ? null : c.address) }, live2(c) && c.open && { text: S.take.title, icon: 'clock', go: () => go(homeOf(c.address) + '/collect') }, { text: c.open ? S.co.proposals : S.co.openPage, icon: 'file', go: () => go(homeOf(c.address) + (c.open ? '/proposals' : '/edit')) }, { text: S.co.part, icon: 'x', danger: 1, go: again(() => api('/me/companies/' + c.address, { method: 'DELETE' })) }]) }, icon('more')));
    const join = act(S.add, async () => { clearErr(box); const a = i.value.trim().toLowerCase(); if (!ADDR.test(a)) { i.focus(); throw { say: S.co.badAddress }; } await api('/me/companies/' + a, { method: 'PUT' }); toast(S.co.joined); draw(); });
    /* 持席钱包：签一次名，证明它是这个账号的 */
    const sign = async () => { const W = await import('./wallet.js'), w = await pickWallet(), from = await W.connect(w), q = await api('/me/wallets', { method: 'POST', body: { address: from } }); await api('/me/wallets', { method: 'POST', body: { nonce: q.nonce, signature: await W.signText(w, from, q.message) } }); toast(S.co.walletIn); draw(); };
    const purse = a => el('div', { class: 'row' }, icon('wallet', 20), el('span', { class: 'v mono' }, short(a)), el('button', { type: 'button', class: 'iconbtn sm', 'aria-label': S.remove, onclick: again(async () => { if (await confirm({ title: S.co.walletOut, text: S.co.walletOutSay, yes: S.remove, danger: 1 })) await api('/me/wallets/' + a, { method: 'DELETE' }); }) }, icon('x', 17)));
    if (!v.named) return put(box, empty(S.co.needHandle, btn(S.co.setHandle, () => needHandle(draw), 'primary')));
    put(box, asks.map(ask), rest.length > 0 && el('div', { class: 'box' }, rest.map(row)),
      el('section', { class: 'sec' }, el('div', { class: 'bar' }, el('h2', {}, S.co.wallets), act([icon('plus', 17), S.add], sign, 'sm')), el('p', { class: 'hint' }, S.co.walletsSay), v.wallets.length > 0 && el('div', { class: 'box' }, v.wallets.map(purse))),
      el('form', { class: 'panel', onsubmit: e => { e.preventDefault(); join.click(); } }, el('b', {}, S.co.join), field(S.co.address, i), errLine(), el('div', { class: 'keys end' }, join)),
      v.acts.length ? [el('h3', { class: 'mini' }, S.co.mineActs), el('div', { class: 'box' }, v.acts.map(actRow))] : null);
  };
  await draw(); return live.on('act', draw);
}

/* ---------- 新建项目时的收款方 */
export function payee(cur, changed) {
  let on = !!cur, found = null, f = null, seen = 0; const i = el('input', { class: 'inp mono', name: 'payee', placeholder: S.co.address + '  0x…', spellcheck: 'false', value: cur || '' }), out = el('div', { class: 'payee', hidden: !on }), say = el('div', { class: 'stack' }), err = el('p', { class: 'hint warnline', role: 'alert' });
  const look = async () => { const a = i.value.trim().toLowerCase(), n = ++seen; found = null; f = null; put(say); put(err); if (!a) return; if (!ADDR.test(a)) return put(err, S.co.badAddress); let c; try { c = await api('/companies/' + a); } catch (e) { return n === seen && put(err, why(e)); } if (n !== seen) return; if (!c.real) return put(err, S.err.E_NO_COMPANY); if (c.over || c.state === 'closed') return put(err, c.over ? S.co.over : S.co.closed); found = c; if (c.name) put(say, el('p', { class: 'note' }, icon('company', 17), el('b', {}, c.name))); else { f = pageForm(); put(say, el('p', { class: 'hint' }, S.co.withPage), f.parts); } };
  i.addEventListener('change', look); put(out, i, err, say); if (cur) look();
  return { on: () => on, out, choose(v) { on = v; out.hidden = !v; if (v && !i.value) { api('/me/companies').then(r => { const c = r.companies.find(c => c.state === 'ok'); if (c && !i.value) { i.value = c.address; look(); } }).catch(() => { }); i.focus(); } changed?.(); }, async read() { if (!on) return {}; if (!found) { await look(); if (!found) { i.focus(); throw { say: err.textContent || S.co.badAddress }; } } return { company: found.address, page: f ? f.read() : undefined }; } };
}
