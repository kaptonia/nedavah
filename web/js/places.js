/* 国家与地区：代码、名字，和选地区的弹窗。名字用浏览器自带的地区名。 */
import { el, put, icon, btn, S, LANG, sheet, empty } from './util.js';
const said = l => new Intl.DisplayNames([l], { type: 'region' }), names = said(LANG === 'zh' ? 'zh-CN' : 'en'), other = said(LANG === 'zh' ? 'en' : 'zh-CN');
export const place = c => { if (c === '*') return S.shop.world; try { return names.of(c.split('-')[0]); } catch { return c; } };
export const places = (l, rest) => l.map(c => c === '*' && rest ? S.make.rest : place(c)).join(LANG === 'zh' ? '、' : ', ');
/* 按洲分，没有常住居民的不列；古巴、伊朗、朝鲜，行会不接案，也不列 */
const REG = {
  top: 'CN HK TW MO JP KR SG MY US CA GB DE FR AU NZ',
  as: 'CN HK TW MO JP KR SG MY TH VN ID PH IN BD LK NP PK KH LA MM MN BN MV BT TL AF KZ UZ KG TJ TM GE AM AZ',
  eu: 'GB IE FR DE NL BE LU CH AT ES PT IT SE NO DK FI IS PL CZ SK HU RO BG GR HR SI RS BA ME MK AL XK EE LV LT UA MD BY RU MT MC AD SM LI VA FO GI GG JE IM AX SJ',
  na: 'US CA GL PM', la: 'MX BR AR CL CO PE UY PY BO EC VE PA CR GT HN NI SV BZ DO HT JM PR TT BB BS GY SR GF GP MQ AW CW SX BQ KY TC VG VI AG AI BL BM DM FK GD KN LC MF MS VC',
  me: 'AE SA QA KW BH OM IL JO LB IQ SY YE PS TR CY', af: 'ZA EG MA DZ TN LY NG GH KE ET TZ UG RW SN CI CM CD CG GA AO MZ ZM ZW BW NA SZ LS MG MU SC RE YT KM MW BI SS SD SO DJ ER TD CF NE ML BF BJ TG SL LR GN GW GM MR CV ST GQ EH SH',
  oc: 'AU NZ FJ PG NC PF SB VU WS TO KI FM MH PW NR TV AS GU MP CK NU TK WF NF PN CC CX',
};
for (const k of Object.keys(REG)) REG[k] = REG[k].split(' ');
export const LANDS = [...new Set(Object.values(REG).flat())];
/* 选地区。lead：排在最前的几处；note：各处写什么（运费、不寄送）；many：可以选几处，按「完成」一起交回；rest：多一项「其余国家和地区」；without：不列的 */
export function pickPlace({ title, cur, lead = [], note = () => null, tail, many, rest, without = [], done }) {
  const gone = new Set(without), on = new Set(many ? [] : cur ? [cur] : []); let tab = lead.length ? 'lead' : 'top', q = '';
  const find = el('input', { type: 'search', name: 'land', placeholder: S.land.find, 'aria-label': S.land.find, autocomplete: 'off', oninput: () => { q = find.value.trim().toLowerCase(); draw(); } }), tabs = el('div', { class: 'landtabs' }), list = el('div', { class: 'lands' });
  const one = c => el('button', { type: 'button', class: 'land', 'data-cc': c, 'aria-pressed': String(on.has(c)), onclick: e => { if (!many) { s.close(); return done(c); } on.has(c) ? on.delete(c) : on.add(c); e.currentTarget.setAttribute('aria-pressed', String(on.has(c))); foot(); } }, el('span', {}, c === '*' ? S.make.rest : place(c)), (n => n && el('small', {}, n))(note(c)), icon('check', 15, 2.6));
  const hit = c => place(c).toLowerCase().includes(q) || other.of(c).toLowerCase().includes(q) || c.toLowerCase() === q, keys = [...(lead.length ? ['lead'] : []), ...Object.keys(REG)];
  function draw() {
    tabs.hidden = !!q; put(tabs, keys.map(k => el('button', { type: 'button', class: 'chip net', 'aria-pressed': String(k === tab), onclick: () => { tab = k; draw(); list.scrollTop = 0; } }, S.land.r[k])));
    const l = (q ? LANDS.filter(hit) : tab === 'lead' ? lead : REG[tab]).filter(c => !gone.has(c)); put(list, rest && !gone.has('*') && !q && one('*'), l.length ? l.map(one) : !(rest && !q) && empty(S.land.none), !q && tab === 'lead' && tail && el('p', { class: 'landtail' }, el('span', {}, S.make.rest), el('small', {}, tail)));
  }
  const go = many && btn(S.done, () => { s.close(); done([...on]); }, 'primary'), foot = () => { if (go) go.disabled = !on.size; };
  const s = sheet({ title, body: el('div', { class: 'landpick' }, el('div', { class: 'cfind' }, icon('search', 17), find), tabs, list), foot: [btn(S.cancel, () => s.close()), go || null] }); s.box.classList.add('tall'); draw(); foot();
}
/* 填表用的键：样子同输入框，点开是上面的弹窗 */
export function placeKey(cur, title) { const b = el('button', { type: 'button', class: 'inp landkey', name: 'land', value: cur, onclick: () => pickPlace({ title, cur: b.value, done: c => { b.value = c; show(); b.dispatchEvent(new Event('change', { bubbles: true })); } }) }), show = () => put(b, el('span', {}, place(b.value)), icon('down', 16)); b.set = v => { b.value = v; show(); }; show(); return b; }
