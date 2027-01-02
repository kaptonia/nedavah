/* 添加到桌面：浏览器给了安装的键就直接用它，没有给的写清在哪里点。已经在独立窗口里的不再问。 */
import { el, sheet, btn, S, toast } from './util.js';
let offer = null; addEventListener('beforeinstallprompt', e => { e.preventDefault(); offer = e; }); addEventListener('appinstalled', () => { offer = null; });
export const standing = () => matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;
/* 从桌面图标打开的：照应用的版式画 */
export const APP = standing(); if (APP) document.documentElement.classList.add('app');
const where = () => {
  const u = navigator.userAgent, ios = /iPhone|iPad|iPod/.test(u) || /Macintosh/.test(u) && navigator.maxTouchPoints > 1;
  if (/MicroMessenger|QQ\/|Weibo|FBA[NV]|Instagram|Line\//.test(u)) return 'none'; if (ios) return 'ios'; if (/Android/.test(u)) return 'android';
  if (/Chrome\//.test(u)) return 'chrome'; return /Macintosh/.test(u) && /Safari\//.test(u) ? 'mac' : 'none';
};
export async function install() {
  if (offer) { const o = offer; offer = null; await o.prompt(); return; }
  const at = where(), steps = S.put2[at], s = sheet({ title: S.put2.title, body: [el('div', { class: 'appmark' }, el('img', { src: '/app-192.png', alt: '', width: 72, height: 72 }), el('b', {}, 'nedavah')),
    steps ? el('ol', { class: 'steps3' }, steps.map(x => el('li', {}, x))) : el('p', { class: 'say center' }, S.put2.other), at === 'ios' && el('p', { class: 'hint center' }, S.put2.again)], foot: [btn(S.close, () => s.close())] });
}
