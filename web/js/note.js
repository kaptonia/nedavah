/* 作品旁边由作者写的说明，和读者的点赞、收藏 */
import { el, put, api, icon, btn, S, why, toast, act, errLine, clearErr, bones, empty, sheet, seg, day, store, field, shrink } from './util.js';
import { me, needLogin } from './session.js';
import { live } from './live.js';
import { title, go } from './main.js';
import { render, refs, REF } from './md.js';
import { emoji } from './emoji.js';
const LONG = 50000, PICS = 20, TALL = 720;

/* ---------- 点赞与收藏：按下就变，没成再变回来；数目随推送跟着走 */
export function marks(w, off) {
  const one = (k, n, path, ic, on, idle, done) => {
    const num = el('span', { class: 'num' }), word = el('span', {}), b = el('button', { type: 'button', class: 'btn mark', onclick: () => needLogin(async () => { if (b.dataset.busy) return; b.dataset.busy = 1; const was = w[k]; w[k] = !was; w[n] = Math.max(0, w[n] + (was ? -1 : 1)); paint(); try { const r = await api(`/me/${path}/` + w.id, { method: was ? 'DELETE' : 'PUT' }); w.likes = r.likes; w.saves = r.saves; } catch (e) { w[k] = was; w[n] = Math.max(0, w[n] + (was ? 1 : -1)); toast(why(e)); } delete b.dataset.busy; paint(); }) }, icon(ic, 18), word, num);
    const paint = () => { b.setAttribute('aria-pressed', String(!!w[k])); word.textContent = w[k] ? done : idle; num.textContent = w[n] ? w[n].toLocaleString('en-US') : ''; num.hidden = !w[n]; }; paint(); return { b, paint };
  }, a = one('liked', 'likes', 'likes', 'heart', 1, S.note2.like, S.note2.liked), s = one('saved', 'saves', 'saves', 'save', 1, S.save2, S.work.kept);
  off.push(live.on('marks', d => { if (d.id !== w.id) return; w.likes = d.likes; w.saves = d.saves; if (!a.b.dataset.busy) a.paint(); if (!s.b.dataset.busy) s.paint(); })); return [a.b, s.b];
}

/* ---------- 作品页上的说明 */
export function note(w) {
  const n = w.note, own = !!w.post, edit = `/w/${w.id}/${own ? 'edit' : 'note'}`; if (own && !n) return null; if (n?.hidden) return el('p', { class: 'note' }, icon('warn', 17), S.note2.hidden(S.rule[n.hidden]));
  if (!n) return w.mine ? el('a', { class: 'ask2 addnote', href: edit }, el('span', {}, S.note2.none), el('span', { class: 'btn sm' }, S.note2.write)) : null;
  const body = el('div', { class: 'md' }, render(n.body, n.pics, 0, w.post?.cards)), more = btn([S.note2.all, icon('down', 16)], () => { box.classList.remove('cut'); more.remove(); }, 'sm all'), box = el('section', { class: 'notebox' }, body, el('p', { class: 'when' }, el('small', {}, n.edited ? S.note2.edited(day(n.edited)) : day(n.at)), w.mine && el('a', { class: 'linkbtn', href: edit }, S.edit)));
  body.addEventListener('click', e => { const i = e.target.closest('figure img'); if (i) sheet({ title: i.alt || S.note2.pic, wide: true, body: el('img', { class: 'full', src: i.src, alt: i.alt }), foot: [btn(S.close, () => document.querySelector('.mask.on header .iconbtn')?.click()), null] }); });
  /* 很长的先收起一截，自己按才展开；发在本站的就是正文，不收 */
  if (!own) requestAnimationFrame(() => { if (body.scrollHeight > TALL * 1.35) { box.classList.add('cut'); body.after(more); } }); return box;
}

/* ---------- 编辑器：说明与本站文章共用。host 里要有一行 .err；changed 在每次改动之后叫 */
export function editor({ host, value, pics: had, cards: known, hint, label, changed, video }) {
  const pics = new Map(had.map(p => [p.id, p])), cards = { ...known }, asked = new Set(); let busy = 0;
  const t = el('textarea', { class: 'ta mdta', name: 'body', maxlength: LONG, placeholder: hint, 'aria-label': label }, value), f = el('input', { type: 'file', accept: 'image/*', multiple: true, hidden: true }), seen = el('div', { class: 'md mdsee', hidden: true }), strip = el('div', { class: 'mdpics' }), cnt = el('small', { class: 'cnt' }), state = el('small', { class: 'cnt', role: 'status' }), err = errLine();
  /* 经由浏览器自己的插入，撤销键才管用 */
  const type = s => { t.focus(); if (!document.execCommand('insertText', false, s)) { t.setRangeText(s, t.selectionStart, t.selectionEnd, 'end'); t.dispatchEvent(new Event('input')); } };
  const around = (m, word) => { const a = t.selectionStart, s = t.value.slice(a, t.selectionEnd) || word; type(m + s + m); t.setSelectionRange(a + m.length, a + m.length + s.length); };
  const ahead = mark => { const a = t.value.lastIndexOf('\n', t.selectionStart - 1) + 1, e = t.selectionEnd, z = t.value.indexOf('\n', e), end = z < 0 ? t.value.length : z, l = t.value.slice(a, end).split('\n'), had = l.every(x => x.startsWith(mark)); t.setSelectionRange(a, end); type(l.map(x => had ? x.slice(mark.length) : mark + x).join('\n')); };
  const link = () => { const a = t.selectionStart, s = t.value.slice(a, t.selectionEnd), u = /^https?:\/\/\S+$/.test(s); type(u ? `[${S.note2.words}](${s})` : `[${s || S.note2.words}](https://)`); const at = u ? a + 1 : a + (s || S.note2.words).length + 3; t.setSelectionRange(u ? at : at, u ? at + S.note2.words.length : at + 8); };
  const said = m => { err.textContent = m; err.classList.add('on'); };
  /* 视频只放链接：先问清是谁的哪一件，再写进单独一行 */
  const film = () => { const i = el('input', { class: 'inp', placeholder: 'https://', name: 'video', autofocus: true }), s = sheet({ title: S.note2.video, body: [field(S.note2.videoLabel, i, S.note2.videoSay), errLine()], foot: [btn(S.cancel, () => s.close()), act(S.note2.insert, async () => { clearErr(s.box); if (!i.value.trim()) return i.focus(); const { card } = await api('/posts/look', { method: 'POST', body: { url: i.value } }); if (!card) throw { say: S.note2.notVideo }; cards[card.url] = card; s.close(); const b = t.value.slice(0, t.selectionStart), c = t.value.slice(t.selectionEnd); type((!b || b.endsWith('\n\n') ? '' : b.endsWith('\n') ? '\n' : '\n\n') + card.url + '\n' + (c && !c.startsWith('\n') ? '\n' : '')); })] }); i.focus(); };
  async function send(files) {
    files = [...files].filter(x => x.type.startsWith('image/')); if (!files.length || busy) return; clearErr(host); const room = PICS - refs(t.value).length; if (files.length > room) said(S.note2.full); files = files.slice(0, Math.max(0, room)); busy = files.length; let n = 0;
    for (const x of files) { put(state, S.note2.sending(++n, files.length)); try { const p = await api('/works/pictures', { method: 'POST', raw: true, body: await shrink(x) }); pics.set(p.id, p); const a = t.selectionStart, b = t.value.slice(0, a), c = t.value.slice(t.selectionEnd); type((!b || b.endsWith('\n\n') ? '' : b.endsWith('\n') ? '\n' : '\n\n') + `![](pic:${p.id})\n` + (c && !c.startsWith('\n') ? '\n' : '')); } catch (e) { said(x.name + '：' + (e.code === 'E_FORM' ? S.me.badImage : why(e))); } } busy = 0; put(state); look();
  }
  f.addEventListener('change', async () => { await send(f.files); f.value = ''; }); t.addEventListener('paste', e => { if (e.clipboardData?.files.length) { e.preventDefault(); send(e.clipboardData.files); } });
  const area = el('div', { class: 'mdbox' }); for (const k of ['dragenter', 'dragover']) area.addEventListener(k, e => { if (e.dataTransfer?.types.includes('Files')) { e.preventDefault(); area.classList.add('over'); } }); area.addEventListener('dragleave', e => { if (!area.contains(e.relatedTarget)) area.classList.remove('over'); }); area.addEventListener('drop', e => { area.classList.remove('over'); if (e.dataTransfer?.files.length) { e.preventDefault(); send(e.dataTransfer.files); } });
  const tool = (label, face, fn) => el('button', { type: 'button', class: 'iconbtn', 'aria-label': label, title: label, onpointerdown: e => e.preventDefault(), onclick: fn }, face), g = x => el('span', { class: 'gl', 'aria-hidden': 'true' }, x);
  const tools = el('div', { class: 'tools', role: 'toolbar', 'aria-label': S.note2.tools }, tool(S.note2.head, g('H'), () => ahead('## ')), tool(S.note2.bold, el('b', { class: 'gl' }, 'B'), () => around('**', S.note2.words)), tool(S.note2.list, icon('list', 19), () => ahead('- ')), tool(S.note2.quote, icon('quote', 19), () => ahead('> ')), tool(S.note2.link, icon('link', 19), link), tool(S.note2.pics, icon('image', 19), () => f.click()), video && tool(S.note2.video, icon('play', 19), film), tool(S.note2.emoji, icon('smile', 19), e => emoji(e.currentTarget, type)));
  /* 图注直接写在图下面，不用去文字里找那一行 */
  const strips = new Map(), look = () => {
    const at = refs(t.value), alt = new Map([...t.value.matchAll(REF)].map(m => [m[2], m[1]])); put(cnt, at.length ? S.note2.count(at.length, PICS) : ''); for (const k of [...strips.keys()]) if (!at.includes(k)) strips.delete(k);
    for (const k of at) { const p = pics.get(k); if (!p) continue; if (!strips.has(k)) { const c = el('input', { class: 'inp', maxlength: 80, placeholder: S.note2.caption, 'aria-label': S.note2.caption, oninput: () => { t.value = t.value.replace(REF, (m, _, x) => x === k ? `![${c.value.replace(/[[\]\n]/g, '')}](pic:${k})` : m); keep(); } }); strips.set(k, el('figure', {}, el('img', { src: `/avatars/${p.sha}-s.jpg`, alt: '' }), el('button', { type: 'button', class: 'iconbtn sm', 'aria-label': S.remove, title: S.remove, onclick: () => { t.value = t.value.replace(REF, (m, _, x) => x === k ? '' : m).replace(/\n{3,}/g, '\n\n'); keep(); look(); } }, icon('x', 14)), c)); } const c = strips.get(k).querySelector('input'); if (document.activeElement !== c) c.value = alt.get(k) || ''; }
    const l = at.map(k => strips.get(k)).filter(Boolean); if (l.length !== strip.children.length || l.some((x, i) => strip.children[i] !== x)) put(strip, l);
  };
  const keep = () => changed?.(), grow = () => { const y = scrollY; t.style.height = 'auto'; t.style.height = Math.max(300, t.scrollHeight + 2) + 'px'; scrollTo(0, y); };
  t.addEventListener('input', () => { grow(); look(); keep(); });
  /* 预览：单独成行、还没问过的平台链接，问一次再画成卡片 */
  const paint = () => put(seen, t.value.trim() ? render(t.value, [...pics.values()], 0, video ? cards : null) : el('p', { class: 'quietline' }, S.note2.blank));
  const which = v => { const s = v === 'see'; seen.hidden = !s; t.hidden = tools.hidden = strip.hidden = s; if (!s) return grow(); paint(); if (video) for (const u of t.value.split('\n').map(x => x.trim()).filter(x => /^https:\/\/\S+$/.test(x) && !cards[x] && !asked.has(x)).slice(0, 10)) { asked.add(u); api('/posts/look', { method: 'POST', body: { url: u } }).then(r => { if (r.card) { cards[u] = r.card; if (!seen.hidden) paint(); } }).catch(() => { }); } };
  put(area, tools, t, seen);
  return { bar: el('div', { class: 'bar' }, seg([['write', S.note2.edit], ['see', S.note2.see]], 'write', which), cnt), area, strip, pick: f, err, state, t, value: () => t.value, set: v => { t.value = v; grow(); look(); }, pics: () => refs(t.value).map(k => pics.get(k)).filter(Boolean), wait: () => { if (busy) throw { say: S.note2.wait }; }, start: () => { grow(); look(); } };
}

/* ---------- 写说明 */
export async function form(page, id) {
  const host = el('div', { class: 'wrap subpage slimmer' }); put(page, host); put(host, bones(3)); let w; try { w = await api('/works/' + id); } catch (e) { return put(host, empty(why(e))); } if (!w.mine) return put(host, empty(me.v ? S.err.E_FORBIDDEN : S.err.E_AUTH)); if (w.post) return go(`/w/${id}/edit`, { replace: true }); title(S.note2.title);
  const was = w.note?.body || '', K = 'note.' + id, kept = store.get(K), back = '/w/' + id; let timer;
  const flush = () => { clearTimeout(timer); timer = null; if (e.value() === was) store.del(K); else store.set(K, { body: e.value(), pics: e.pics() }); }, e = editor({ host, value: kept?.body ?? was, pics: [...(w.note?.pics || []), ...(kept?.pics || [])], hint: S.note2.hint, label: S.note2.title, changed: () => { clearTimeout(timer); timer = setTimeout(flush, 300); } });
  const draft = kept && kept.body !== was && el('p', { class: 'note' }, S.note2.draft, el('button', { type: 'button', class: 'linkbtn', onclick: () => { e.set(was); flush(); draft.remove(); } }, S.note2.drop));
  put(host, el('header', { class: 'subtop' }, el('a', { class: 'iconbtn', href: back, 'aria-label': S.back }, icon('back')), el('div', {}, el('h1', {}, S.note2.title), el('p', { class: 'hint' }, w.title))),
    el('div', { class: 'mdform' }, draft, e.bar, e.area, e.strip, e.pick, e.err, el('footer', { class: 'mdfoot' }, el('a', { class: 'btn', href: back }, S.cancel), e.state, act(S.save, async () => { clearErr(host); e.wait(); await api(`/works/${id}/note`, { method: 'PUT', body: { body: e.value() } }); clearTimeout(timer); timer = null; store.del(K); go(back); }, 'primary'))));
  e.start(); e.t.focus({ preventScroll: true }); return () => { if (timer) flush(); };
}
