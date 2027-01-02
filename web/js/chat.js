/* 消息：左边会话，右边当前这一个（room.js）。换会话时左边不动。 */
import { el, put, api, icon, btn, S, why, toast, sheet, act, errLine, field, empty, bones, avatar, tick, wears, nameOf, menu, confirm, ago, store, wait, swap, isPhone } from './util.js';
import { me, openLogin, onMe, needKey, needHandle } from './session.js';
import { title, go } from './main.js';
import { face, label, mark, people } from './chatbits.js';
import { room } from './room.js';
import * as M from './talks.js';
const T = M.T; let top = 0, tab = 'all';
const KINDS = { all: () => true, unread: t => t.unread > 0, dm: t => t.kind === 'dm', group: t => t.kind === 'group' || t.kind === 'room', shop: t => t.kind === 'shop' };
/* 一个会话能做的几件事：列表里右键或长按、会话里的「更多」，是同一份 */
export const flag = (id, k, v) => api(`/talks/${id}/mine`, { method: 'PUT', body: { [k]: v } }).then(() => M.reload(id)).catch(e => toast(why(e)));
export function leaving(t) {
  if (t.kind === 'dm' || t.kind === 'shop') return { text: S.chat.del, icon: 'trash', danger: 1, go: async () => { if (!await confirm({ title: S.chat.del, text: S.chat.delSay, yes: S.chat.del, danger: 1 })) return; await api('/talks/' + t.id, { method: 'DELETE' }).then(() => { T.open.delete(t.id); return M.reload(t.id); }).catch(e => toast(why(e))); if (location.pathname.endsWith(t.id)) go('/messages'); } };
  return { text: S.chat.leave, icon: 'back', danger: 1, go: async () => { if (!await confirm({ title: S.chat.leave, text: t.kind === 'room' && t.me.role === 'owner' && t.root ? S.chat.leaveRoom : S.chat.leaveSay, yes: S.chat.leave, danger: 1 })) return; await api('/talks/' + t.id, { method: 'DELETE' }).then(() => M.reload(t.id)).catch(e => toast(why(e))); if (location.pathname.endsWith(t.id)) go('/messages'); } };
}
export const keeping = t => [{ text: t.me.pinned ? S.chat.unpin : S.chat.pin, icon: 'pin', go: () => flag(t.id, 'pinned', !t.me.pinned) }, { text: t.me.muted ? S.chat.unmute : S.chat.mute, icon: 'mute', go: () => flag(t.id, 'muted', !t.me.muted) }];
export default async function (page, start) {
  title(S.nav.chat); let id = start, filter = '', close = null, up = false; const off = [];
  const find = el('input', { name: 'find', type: 'search', placeholder: S.chat.find, 'aria-label': S.chat.find, autocomplete: 'off', oninput: () => { filter = find.value.trim().toLowerCase(); list(); } }), tabs = el('div', { class: 'cfilters', role: 'tablist' }), strip = el('div'), body = el('div', { class: 'clist', role: 'list', onscroll: () => { top = body.scrollTop; } });
  const side = el('section', { class: 'cside', 'aria-label': S.nav.chat }), wrap = el('div', { class: 'chat wrap' + (id ? ' in' : '') }, side); let main = el('section', { class: 'cmain' }); wrap.append(main); put(page, wrap);
  const starting = e => menu(e.currentTarget, [{ text: S.chat.newDm, icon: 'chat', go: newDm }, { text: S.chat.newGroup, icon: 'people', go: () => newGroup() }, me.v.root && { text: S.chat.newRoom, icon: 'home', go: newRoom }, '-', { text: S.chat.rooms, icon: 'search', go: browse }, { text: S.me.privacy, icon: 'lock', go: () => go('/me/privacy') }]);
  const frame = () => put(side, me.v ? [el('header', {}, el('h1', {}, S.nav.chat), el('button', { type: 'button', class: 'iconbtn cnew', 'aria-label': S.chat.start, title: S.chat.start, onclick: starting }, icon('edit', 19))), el('label', { class: 'cfind' }, icon('search', 17), find), tabs, strip, body] : empty(S.chat.login, btn(S.in.go, () => openLogin(), 'primary')));
  const sayer = t => { const m = t.lastRead; if (!m || m.gone || m.v?.t === 'sys') return ''; return m.from === me.v.address ? S.chat.you : t.kind === 'group' || t.kind === 'room' ? nameOf(t.members.find(x => x.account === m.from)?.by || { address: m.from }) + '：' : ''; };
  const row = t => {
    const on = t.id === id, fresh = t.unread > 0 && t.me.state === 'active', typing = [...(T.typing.get(t.id)?.keys() || [])].length > 0, draft = !on && store.get('draft.' + t.id, null)?.text?.trim();
    const a = el('a', { role: 'listitem', href: '/messages/' + t.id, 'data-id': t.id, class: (on ? 'on ' : '') + (fresh ? 'new' : ''), 'aria-current': on ? 'true' : null }, face(t, 48), el('div', {},
      el('p', {}, el('b', {}, el('bdi', {}, label(t))), mark(t), t.kind === 'dm' && wears(t.other?.by), t.kind === 'room' && el('span', { class: 'tag' }, S.chat.open), el('time', {}, t.last ? ago(t.last.at || t.lastAt) : '')),
      el('p', {}, el('span', { class: 'pv' }, typing ? el('i', {}, S.chat.typing) : draft ? [el('i', {}, S.chat.draft), ' ', draft] : (x => x ? [sayer(t), x] : S.chat.noneYet)(M.preview(t.lastRead))), t.me.muted && icon('mute', 14), t.me.pinned && icon('pin', 14), fresh && el('em', { class: t.me.muted ? 'quiet' : '' }, t.unread > 99 ? '99+' : t.unread))));
    a.addEventListener('contextmenu', e => { e.preventDefault(); menu(a.querySelector('time'), [...(t.me.state === 'active' ? keeping(t) : []), fresh && { text: S.chat.seen, icon: 'check', go: () => M.seen(t.id) }, '-', leaving(t)]); }); return a;
  };
  function list() {
    if (!me.v) return; const all = [...T.list.values()].filter(t => t.me && !t.me.hidden).sort((a, b) => (b.me.pinned - a.me.pinned) || b.lastAt - a.lastAt), ask = all.filter(t => t.me.state === 'request'), rest = all.filter(t => t.me.state !== 'request'); if (tab === 'ask' && !ask.length) tab = 'all';
    /* 只列用得上的几栏 */ const has = Object.keys(KINDS).filter(k => k === 'all' || k === tab || rest.some(KINDS[k])), many = has.length > 2 || ask.length > 0; tabs.hidden = !many; put(tabs, many && [...has.map(k => [k, S.chat.by[k]]), ...(ask.length ? [['ask', S.chat.asks(ask.length)]] : [])].map(([k, x]) => el('button', { type: 'button', role: 'tab', 'aria-selected': String(k === tab), class: k === 'ask' ? 'ask' : '', onclick: () => { tab = k; body.scrollTop = 0; list(); } }, x)));
    put(strip, !me.key && el('div', { class: 'strip' }, icon('lock', 18), el('span', {}, me.v.messages ? S.key.elsewhere : S.key.off), act(me.v.messages ? S.key.open : S.key.go, async () => { await needKey(); await M.wake(true); }, 'sm')));
    const l = (tab === 'ask' ? ask : rest.filter(KINDS[tab])).filter(t => !filter || label(t).toLowerCase().includes(filter) || (t.other?.by?.handle || '').includes(filter));
    put(body, !T.ready ? bones(6) : l.length ? l.map(row) : filter ? empty(S.home.nothing) : tab === 'all' ? blank() : empty(S.chat.none)); body.scrollTop = top;
  }
  const blank = () => el('div', { class: 'cblank' }, el('i', {}, icon('chat', 26, 1.6)), el('b', {}, S.chat.none), el('p', {}, S.chat.noneSay), el('div', { class: 'keys' }, btn(S.chat.newDm, newDm, 'primary sm'), btn(S.chat.rooms, browse, 'sm')));
  /* 没有选会话时的右边 */
  const idle = () => el('div', { class: 'cblank big' }, el('i', {}, icon('chat', 34, 1.5)), el('b', {}, S.chat.pick), el('p', {}, S.chat.pickSay), me.v && el('div', { class: 'keys' }, btn(S.chat.newDm, newDm, 'sm'), btn(S.chat.newGroup, () => newGroup(), 'sm')));
  /* 换会话：新的在后面备好再换上 */
  let turn = 0, stood = null; const enter = async fresh => {
    const n = ++turn, old = main, next = el('section', { class: 'cmain soon' }), was = close; close = null; was?.();
    if (!id) put(next, idle());
    else {
      if (!T.list.has(id) && !fresh) { if (me.v) await M.wake(); if (!T.list.has(id)) await M.reload(id); } if (n !== turn) return;
      if (!T.list.has(id)) put(next, el('div', { class: 'cblank big' }, me.v ? [el('b', {}, S.chat.gone), el('a', { class: 'btn', href: '/messages' }, S.back)] : [el('b', {}, S.chat.login), btn(S.in.go, () => openLogin(), 'primary')]));
    }
    stood = T.list.get(id)?.me?.state; wrap.append(next); if (id && T.list.has(id)) { const r = room(next, id); close = r.close; await Promise.race([r.ready, wait(400)]); } if (n !== turn) return next.remove();
    wrap.classList.toggle('in', !!id); swap(old, next); main = next; if (id && !isPhone()) next.querySelector('.cinput textarea')?.focus({ preventScroll: true });
  };
  frame(); list(); off.push(M.onTalks((k, i) => { list(); /* 被移出，或又回来了：画面跟着变，不为此再去问一遍 */ if (up && k === 'talk' && i === id && (T.list.has(id) !== !!close || stood === 'pending' && T.list.get(id)?.me?.state === 'active')) enter(true); }), onMe(() => { frame(); list(); if (up && id && (!close || !me.v)) enter(); }));
  await enter(); up = true; list(); const clock = setInterval(list, 60000); off.push(() => clearInterval(clock));
  const leave = () => { turn++; close?.(); off.forEach(f => f()); }; leave.move = async to => { if (to === id) return; id = to; list(); await enter(); }; return leave;
}
const newDm = () => needHandle(() => people(S.chat.newDm, p => M.write(p.address), [], true));
const newGroup = () => needHandle(() => { const a = el('input', { class: 'inp', maxlength: 30, autofocus: true, name: 'title' }), b = el('textarea', { class: 'ta', rows: 2, maxlength: 300, name: 'about' }), s = sheet({ title: S.chat.newGroup, body: [field(S.chat.gname, a), field(S.chat.about, b), errLine()], foot: [btn(S.cancel, () => s.close()), act(S.chat.create, async () => { if (!a.value.trim()) return a.focus(); const t = await M.newGroup(a.value.trim(), b.value.trim(), []); s.close(); go('/messages/' + t.id); })] }); a.focus(); });
export const newRoom = () => needHandle(() => { const a = el('input', { class: 'inp', maxlength: 30, name: 'title' }), b = el('textarea', { class: 'ta', rows: 2, maxlength: 300, name: 'about' }), s = sheet({ title: S.chat.newRoom, body: [el('p', { class: 'say' }, S.chat.openSay), field(S.chat.gname, a), field(S.chat.about, b), errLine()], foot: [btn(S.cancel, () => s.close()), act(S.chat.create, async () => { if (!a.value.trim()) return a.focus(); const t = await M.newRoom(a.value.trim(), b.value.trim()); s.close(); go('/messages/' + t.id); })] }); a.focus(); });
const roomLine = r => el('a', { class: 'person line', href: '/messages/' + r.id }, avatar({ name: r.meta.title, address: r.id }, 44), el('div', {}, el('b', {}, r.meta.title), el('small', {}, [r.name, S.chat.people(r.people)].filter(Boolean).join(' · '))), icon('go', 18));
export const roomList = (host, rooms, own) => put(host, rooms.length ? el('div', { class: 'list' }, rooms.map(roomLine)) : empty(S.author.noRooms), own && btn([icon('plus', 17), S.chat.newRoom], newRoom, 'sm'));
async function browse() { const s = sheet({ title: S.chat.rooms, body: bones(3), foot: [btn(S.close, () => s.close()), null] }); try { const r = (await api('/talks/public')).rooms; s.draw({ body: r.length ? el('div', { class: 'list' }, r.map(roomLine)) : empty(S.author.noRooms), foot: [btn(S.close, () => s.close()), null] }); } catch (e) { s.draw({ body: empty(why(e)) }); } }
