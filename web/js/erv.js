/* Eravon 有两个去处：这个浏览器里的网页端，与装在设备上的应用。钥匙各在各处，一笔单只在签它的那一处，所以记下这台设备从哪一处付的。 */
import { conf } from './session.js';
import { store, LANG } from './util.js';
export const web = () => conf.eravon || null;
/* iPhone 与 iPad 没有 Eravon 应用 */
export const noApp = /iPhone|iPad|iPod/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
export const last = () => store.get('payin', null);
export const went = k => store.set('payin', k);
/* 调起应用的链接改成网页端的：各项相同，只带一个 e */
export const byWeb = launch => launch && `${web()}/?${launch.slice(launch.indexOf('?') + 1)}&lang=${LANG}`;
export const webOrders = () => `${web()}/?lang=${LANG}#/orders`;
