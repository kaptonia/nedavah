import { el, put, btn, S, why, empty, act, errLine, avatar, nameOf } from './util.js';
import { me, named, onMe } from './session.js';
import { title, go } from './main.js';
import * as M from './talks.js';
export default async function (page, id) {
  title(S.join.title); const host = el('div', { class: 'wrap col' }); put(page, host); let v; try { v = await M.peek(id, location.hash.slice(1)); } catch (e) { return put(host, empty(e.status === 404 ? S.join.gone : why(e))); } if (['active', 'request'].includes(v.in)) return go('/messages/' + v.talk, { replace: true });
  const draw = () => put(host, el('div', { class: 'panel joincard' }, avatar({ name: v.open?.title || '?', address: v.talk }, 72), el('h1', {}, v.open?.title || S.chat.group), el('p', { class: 'sub' }, S.chat.people(v.people), v.owner ? ' · ' + S.join.by(nameOf(v.owner)) : ''), v.in === 'pending' ? el('p', { class: 'note' }, S.chat.pending) : v.waits ? el('p', { class: 'note' }, S.join.waits) : [errLine(), act(v.approve ? S.join.ask : S.join.go, async () => { await named(); const t = await M.enter(id, v, location.hash.slice(1)); go('/messages/' + t.id); }, 'primary lg')])); draw(); return onMe(draw);
}
