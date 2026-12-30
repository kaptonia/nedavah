/* 地点码与名字，浏览器自带的地区名 */
import { LANG, S } from './util.js';
const names = new Intl.DisplayNames([LANG === 'zh' ? 'zh-CN' : 'en'], { type: 'region' });
export const place = c => { if (c === '*') return S.shop.world; try { return names.of(c.split('-')[0]); } catch { return c; } };
export const places = (l, rest) => l.map(c => c === '*' && rest ? S.make.rest : place(c)).join(LANG === 'zh' ? '、' : ', ');
export const LANDS = 'CN HK TW MO JP KR SG MY TH VN ID PH IN AE TR US CA MX BR AR GB IE FR DE NL BE ES PT IT CH AT SE NO DK FI PL CZ GR AU NZ ZA'.split(' ');
