/* 在本站发布：文章、图集、视频外链，或为放在别处的东西建一页。改也在这里改 */
import { el, put, api, icon, btn, S, why, act, errLine, clearErr, empty, bones, store, shrink, toast } from './util.js';
import { me } from './session.js';
import { title, go } from './main.js';
import { editor } from './note.js';
import { linkCard } from './md.js';
import { directory } from './home.js';

const LINKS = 10, split = v => v.split(/[,，、;；\n]+/).map(x => x.trim()).filter(Boolean);
export default async function (page, id) {
  const host = el('div', { class: 'wrap subpage slimmer' }); put(page, host); let w = null;
  if (id) { put(host, bones(3)); try { w = await api('/works/' + id); } catch (e) { return put(host, empty(why(e))); } if (!w.mine || !w.post) return put(host, empty(me.v ? S.err.E_FORBIDDEN : S.err.E_AUTH)); }
  else if (!me.v?.verified?.length) return put(host, empty(S.err.E_NOT_AUTHOR, el('a', { class: 'btn', href: '/become' }, S.nav.become)));
  title(id ? S.post.change : S.post.here);
  const sent = !id && new URLSearchParams(location.search).get('link'), was = { title: w?.title || '', links: w?.post.links || [], body: w?.note?.body || '', cover: w?.post.cover || null, topics: (w?.topics || []).join('，') }, K = 'post.' + (id || 'new'), kept = store.get(K), now = { ...was, ...kept?.v, ...(sent ? { links: [sent] } : {}) }, back = id ? '/w/' + id : '/a/' + me.v.root;
  let cover = now.cover, timer, recs = null, done = false;
  const t = el('input', { class: 'inp bigtitle', name: 'title', maxlength: 140, placeholder: S.post.title, 'aria-label': S.post.title, value: now.title }), rows = el('div', { class: 'linkrows' }), tags = el('input', { class: 'inp', name: 'topics', 'aria-label': S.work.topics, value: now.topics }), f = el('input', { type: 'file', accept: 'image/*', hidden: true }), face = el('div', { class: 'coverpick' });
  const read = () => ({ title: t.value, links: links(), body: e.value(), cover, topics: tags.value }), flush = () => { clearTimeout(timer); timer = null; const v = read(); if (JSON.stringify(v) === JSON.stringify(was)) store.del(K); else store.set(K, { v, pics: e.pics() }); }, touch = () => { if (done) return; clearTimeout(timer); timer = setTimeout(flush, 300); auto(); };
  /* 外部链接：一行一个，填了一行就多出一行空的，至多十行；每行写完就问一次它是什么 */
  const links = () => [...rows.querySelectorAll('input')].map(x => x.value.trim()).filter(Boolean), spare = () => { const l = [...rows.children]; if (l.length < LINKS && l.every(r => r.querySelector('input').value.trim())) rows.append(line('')); };
  const line = value => {
    let asked = 0; const l = el('input', { class: 'inp', name: 'link', type: 'url', inputmode: 'url', placeholder: 'https://', 'aria-label': S.post.link, value }), about = el('div', { class: 'linksay' }), x = el('button', { type: 'button', class: 'iconbtn', 'aria-label': S.remove, title: S.remove, onclick: () => { asked++; row.remove(); spare(); touch(); } }, icon('x', 17)), row = el('div', { class: 'linkrow' }, el('div', { class: 'bar' }, l, x), about), bare = () => { x.style.visibility = l.value.trim() ? '' : 'hidden'; };
    const look = async () => { const u = l.value.trim(), n = ++asked; put(about); if (!u) return; try { const r = await api('/posts/look', { method: 'POST', body: { url: u, main: true } }); if (n !== asked) return; put(about, r.card ? linkCard(r.card) : el('p', { class: 'hint' }, icon('link', 15), el('b', {}, r.host))); if (r.card && !t.value.trim()) { t.value = r.card.title; touch(); } } catch (e) { if (n === asked) put(about, el('p', { class: 'hint warnline' }, why(e))); } };
    l.addEventListener('input', () => { bare(); spare(); touch(); }); l.addEventListener('change', look); l.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); row.nextElementSibling?.querySelector('input').focus(); } }); bare(); if (value) look(); return row;
  }, fillLinks = v => { put(rows, v.slice(0, LINKS).map(line)); spare(); };
  /* 封面：不选就用第一张图 */
  const auto = () => { const first = e.pics()[0]; put(face, el('span', { class: 'cover' }, icon('image', 26, 1.4), (cover || first) && el('img', { src: `/avatars/${cover || first.sha}-s.jpg`, alt: '' })), el('div', {}, el('p', { class: 'hint' }, cover ? S.post.coverOwn : S.post.coverAuto), el('div', { class: 'keys' }, btn(cover ? S.post.coverSwap : S.post.coverPick, () => f.click(), 'sm'), cover && btn(S.post.coverDrop, () => { cover = null; touch(); }, 'ghost sm')))); };
  const e = editor({ host, value: now.body, pics: [...(w?.note?.pics || []), ...(kept?.pics || [])], cards: w?.post.cards, hint: S.post.hintBody, label: S.post.body, video: true, changed: () => touch() });
  f.addEventListener('change', async () => { if (!f.files[0]) return; try { cover = (await api('/projects/cover', { method: 'POST', raw: true, body: await shrink(f.files[0]) })).sha; touch(); } catch (x) { toast(x.code === 'E_FORM' ? S.me.badImage : why(x)); } f.value = ''; });
  t.addEventListener('input', touch); tags.addEventListener('input', touch); t.addEventListener('keydown', x => { if (x.key === 'Enter') { x.preventDefault(); e.t.focus(); } });
  const draft = kept && JSON.stringify(kept.v) !== JSON.stringify(was) && el('p', { class: 'note' }, S.note2.draft, el('button', { type: 'button', class: 'linkbtn', onclick: () => { t.value = was.title; fillLinks(was.links); tags.value = was.topics; cover = was.cover; e.set(was.body); flush(); auto(); draft.remove(); } }, S.note2.drop));
  const more = !id && el('details', { class: 'withrecs', ontoggle: async x => { if (x.currentTarget.open && !recs) { const d = x.currentTarget, m = await import('./records.js'); recs = m.chooser(); d.append(recs.node); } } }, el('summary', {}, icon('seal', 17), S.recs.withWork, icon('down', 15)));
  const part = (h, ...k) => el('section', {}, el('h2', {}, h), k);
  put(host, el('header', { class: 'subtop' }, el('a', { class: 'iconbtn', href: back, 'aria-label': S.back }, icon('back')), el('div', {}, el('h1', {}, id ? S.post.change : S.post.here), !id && el('p', { class: 'hint' }, S.post.hereSay))),
    el('div', { class: 'mdform formy composer' }, draft, t, e.bar, e.area, e.strip, e.pick, part(S.post.link, rows, el('p', { class: 'hint' }, S.post.linkSay)), part(S.post.cover, face, f), part(S.work.topics, tags, el('p', { class: 'hint' }, S.work.topicsLabel)), more, e.err, el('footer', { class: 'mdfoot' }, el('a', { class: 'btn', href: back }, S.cancel), e.state, act(id ? S.save : S.post.publish, async () => {
      clearErr(host); e.wait(); const v = read(); if (!v.title.trim()) { t.focus(); throw { say: S.post.needTitle }; } if (!v.body.trim() && !v.links.length) { e.t.focus(); throw { say: S.err.E_EMPTY }; } const c = recs?.chosen(), body = { title: v.title, body: v.body, links: v.links, cover: v.cover, topics: split(v.topics) };
      const r = await api('/posts' + (id ? '/' + id : ''), { method: id ? 'PUT' : 'POST', body }); done = true; clearTimeout(timer); timer = null; store.del(K); await directory(true).catch(() => { });
      let fail = null; if (c) try { await api(`/works/${r.work}/records`, { method: 'POST', body: c }); } catch (x) { fail = x; } go('/w/' + r.work + (fail ? '/records' : ''), { replace: true }); if (fail) toast(why(fail), 5000);
    }, 'primary'))));
  e.start(); auto(); fillLinks(now.links); (now.title ? e.t : t).focus({ preventScroll: true }); return () => { if (timer) flush(); };
}
