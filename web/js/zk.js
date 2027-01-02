/* Zikaron 网页端：在另一个子域名上，密钥只在那里。从这里带着要写的内容过去，做完回到原页。
   地址里只有公开的内容；回来时带的也只当线索，写没写成一律以链上读到的为准。 */
import { store, api, LANG } from './util.js'; import { APP } from './install.js';
import { conf } from './session.js';
const b64 = s => btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
export const web = () => conf.zikaron || null;
/* 身份在网页端、且就在这台浏览器里的人。身份在桌面版的人不引到网页端去写：两处各写一份，上链时会撞在同一个序号上 */
export const mine = root => !!web() && !!root && store.get('zk.root', null) === root;
/* back 是本站的路径。mark 只有本站知道：回来时带着它，才是从这里去的那一趟，不是别人给的链接。 */
export function to(o, back) {
  const u = new URL(web()), q = u.searchParams; for (const [k, v] of Object.entries(o)) for (const x of [v].flat()) if (x) q.append(k, x);
  if (back) { const mark = [...crypto.getRandomValues(new Uint8Array(12))].map(x => x.toString(16).padStart(2, '0')).join(''), b = new URL(back, conf.origin); store.set('zk.mark', mark); b.searchParams.set('zk', mark); if (LANG !== 'zh') b.searchParams.set('lang', LANG); q.set('back', b64(b.href)); }
  q.set('lang', LANG); return u.href;
}
/* 从桌面图标打开的，在 iPhone 上与浏览器各存一份，网页端只回得到浏览器。走之前先在站点上开一个等候，浏览器里那一页把身份地址交回来 */
const hold = mark => api('/me/carry', { method: 'POST', body: { mark } }).catch(() => { });
export const leave = async (o, back) => { const u = to(o, back); if (APP && o.do === 'identity') { store.set('zk.wait', Date.now()); await hold(store.get('zk.mark')); } location.href = u; };
/* 等一天；站点那头忘了（过了一小时，或重启过）就再开一次 */
export const waiting = () => APP && Date.now() - store.get('zk.wait', 0) < 864e5 && store.get('zk.mark', null);
export async function carried() { const m = waiting(); if (!m) return null; const r = await api('/me/carry/' + m).catch(e => { if (e.status === 404) hold(m); return null; }); if (r?.identity) store.del('zk.mark'); return r?.identity || null; }
/* 一打开页面就把带回来的收下，从地址栏去掉 */
let got = null, stray = null; {
  const u = new URL(location.href), q = u.searchParams, mark = q.get('zk'), v = k => q.get('zikaron_' + k) || ''; if (mark !== null) {
    if (mark && mark === store.get('zk.mark', null)) { store.del('zk.mark'); got = { done: v('status') === 'done', root: /^0x[0-9a-f]{40}$/i.test(v('identity')) ? v('identity').toLowerCase() : null }; } else if (/^[0-9a-f]{24}$/.test(mark) && v('status') === 'done' && /^0x[0-9a-f]{40}$/i.test(v('identity'))) stray = { mark, root: v('identity').toLowerCase() };
    for (const k of [...q.keys()]) if (k === 'zk' || k.startsWith('zikaron_')) q.delete(k); history.replaceState(history.state, '', u.pathname + u.search + u.hash);
  }
}
export const came = () => { const g = got; got = null; return g; };
/* 不是从这一份里去的：也许桌面上的那一份在等 */
export const strayed = () => { const g = stray; stray = null; return g; };
