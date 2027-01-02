/* 添加到桌面：浏览器给了安装的键就直接用它，没有给的写清在哪里点。已经在独立窗口里的不再问。 */
import { el, sheet, btn, icon, store, S } from './util.js';
let offer = null; addEventListener('beforeinstallprompt', e => { e.preventDefault(); offer = e; }); addEventListener('appinstalled', () => { offer = null; hush(); });
export const standing = () => matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;
/* 从桌面图标打开的：照应用的版式画 */
export const APP = standing(); if (APP) document.documentElement.classList.add('app');
/* 各家的步骤，键名对着 S.put2。iPhone 上 Safari 按版本分，别的浏览器的「分享」在地址栏右边；安卓各家的菜单叫法不同；认不出来的给通用的一份 */
export const steps = (u = navigator.userAgent, touch = navigator.maxTouchPoints) => {
  if (/MicroMessenger|QQ\/|Weibo|FBA[NV]|Instagram|Line\//.test(u)) return [['wx', 'out', 'then']]; const ios = /iPhone|iPod|iPad/.test(u), v = +(/Version\/(\d+)/.exec(u) || [])[1], re = 'again';
  if (ios || /Macintosh/.test(u) && touch > 1) return !/iPhone|iPod/.test(u) ? [['share', 'more', 'add'], re] : /CriOS|FxiOS/.test(u) ? [['addr', 'more', 'add'], 'alt', re] : /EdgiOS|OPT\/|OPiOS|DuckDuckGo|YaBrowser|GSA\//.test(u) || !v ? [['share', 'more', 'add'], 'alt', re] : [v >= 27 ? ['s27', 'more', 'app'] : v === 26 ? ['s26', 'more', 'app'] : ['s18', 'home', 'add'], re];
  if (/Android/.test(u)) return /SamsungBrowser/.test(u) ? [['bars', 'sam', 'put']] : /EdgA\//.test(u) ? [['menu', 'edge', 'put']] : /Firefox\//.test(u) ? [['menu', 'home', 'add']] : /MiuiBrowser|HeyTapBrowser|VivoBrowser|HuaweiBrowser|HonorBrowser|UCBrowser|MQQBrowser|baidu|Quark|OPR\//i.test(u) || !/Chrome\//.test(u) ? [['menu', 'desk', 'put'], 'web'] : [['dots', 'inst', 'put']];
  return /Chrome\//.test(u) ? [['bar', 'ins']] : /Macintosh/.test(u) && /Safari\//.test(u) ? [['file', 'mac']] : [null];
};
export async function install() {
  if (offer) { const o = offer; offer = null; await o.prompt(); return; }
  const [l, ...more] = steps(), W = S.put2, s = sheet({ title: W.title, body: [el('div', { class: 'appmark' }, el('img', { src: '/app-192.png', alt: '', width: 72, height: 72 }), el('b', {}, 'nedavah')),
    l ? el('ol', { class: 'steps3' }, l.map(k => el('li', {}, el('div', {}, el('b', {}, W[k][0]), W[k][1] && el('small', {}, W[k][1]))))) : el('p', { class: 'say center' }, W.other), more.map(k => el('p', { class: 'hint center' }, W[k]))], foot: [btn(S.close, () => s.close())] });
}
/* 手机浏览器顶上的一条。关掉、装好之后都不再出现；从桌面打开的、电脑上的没有 */
const hush = () => { store.set('addbar', 'off'); document.querySelector('.addbar')?.remove(); };
export const addBar = () => APP || store.get('addbar') === 'off' || !/iPhone|iPod|Android.*Mobile/.test(navigator.userAgent) ? '' : el('aside', { class: 'addbar', 'aria-label': S.put2.title }, el('img', { src: '/app-192.png', alt: '', width: 34, height: 34 }), el('b', {}, S.put2.bar1), btn(S.add, install, 'primary sm'), el('button', { type: 'button', class: 'iconbtn', 'aria-label': S.put2.hide, onclick: hush }, icon('x', 17)));
