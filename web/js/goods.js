/* 商品包：Eravon 能直接导入的 eravon.goods.bundle/2。这里只装字与图，签名、上链都在作者自己的 Eravon 里。不碰页面，node 里也能用。 */
const te = new TextEncoder();
const CRC = (() => { const t = new Uint32Array(256); for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } return t; })();
const crc = b => { let c = 0xFFFFFFFF; for (const x of b) c = CRC[(c ^ x) & 255] ^ (c >>> 8); return (c ^ 0xFFFFFFFF) >>> 0; };
const join = p => { const o = new Uint8Array(p.reduce((n, x) => n + x.length, 0)); let i = 0; for (const x of p) { o.set(x, i); i += x.length; } return o; };
/* 只存不压 */
export function zip(files) {
  const body = [], cent = []; let off = 0;
  for (const f of files) {
    const n = te.encode(f.name), l = new DataView(new ArrayBuffer(30)), c = new DataView(new ArrayBuffer(46)), k = crc(f.data);
    l.setUint32(0, 0x04034b50, true); l.setUint16(4, 20, true); l.setUint32(14, k, true); l.setUint32(18, f.data.length, true); l.setUint32(22, f.data.length, true); l.setUint16(26, n.length, true);
    c.setUint32(0, 0x02014b50, true); c.setUint16(4, 20, true); c.setUint16(6, 20, true); c.setUint32(16, k, true); c.setUint32(20, f.data.length, true); c.setUint32(24, f.data.length, true); c.setUint16(28, n.length, true); c.setUint32(42, off, true);
    body.push(new Uint8Array(l.buffer), n, f.data); cent.push(new Uint8Array(c.buffer), n); off += 30 + n.length + f.data.length;
  }
  const size = cent.reduce((a, b) => a + b.length, 0), e = new DataView(new ArrayBuffer(22));
  e.setUint32(0, 0x06054b50, true); e.setUint16(8, files.length, true); e.setUint16(10, files.length, true); e.setUint32(12, size, true); e.setUint32(16, off, true); return join([...body, ...cent, new Uint8Array(e.buffer)]);
}
const canon = o => JSON.stringify(o, (k, v) => v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => a < b ? -1 : 1)) : v);
export const hex = b => [...new Uint8Array(b)].map(x => x.toString(16).padStart(2, '0')).join('');
export const sha = async b => hex(await crypto.subtle.digest('SHA-256', b));
export const newItem = () => 'n' + hex(crypto.getRandomValues(new Uint8Array(7)));
/* 正文里不许混进机器读的块 */
/* 看不见的排版记号也去掉：交易内核见到就不收，商品上了链也不会出现在店里 */
const plain = t => String(t || '').replace(/`{3,}/g, "'''").replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, '').trim();
/* 分类照圣山市场的表。那里两级都要写：只选一级的，写上该级的第一个二级，另加一行 broad 注明没有细分 */
export const TREE = { goods: { books: ['book', 'stationery', 'toys'], apparel: ['clothing', 'shoes', 'bags', 'accessories'], home: ['tableware', 'daily', 'lighting', 'appliances', 'smarthome'], beauty: ['skincare', 'makeup', 'perfume', 'care'], food: ['snacks', 'tea', 'drinks', 'pantry', 'produce'], outdoor: ['gear', 'fitness', 'cycling'], electronics: ['phones', 'computers', 'audio', 'camera', 'wearables', 'gaming'] }, digital: { digital: ['templates', 'courses', 'software'] } };
/* 期限的单位：正式站按天；演练站按分钟，一场才走得完 */
export const lapse = { secs: 86400 };
const brief = () => lapse.secs < 3600, lap = (k, n) => { const s = n * lapse.secs, o = { [k]: String(Math.floor(s / 86400)) }, h = Math.floor(s % 86400 / 3600), m = Math.floor(s % 3600 / 60); if (h) o[k + 'h'] = String(h); if (m) o[k + 'm'] = String(m); return o; };
const leaf = c => c.includes('/') ? c : `${c}/${(TREE.goods[c] || TREE.digital[c])[0]}`;
export const LADDER = { zh: [['交付与条款相符', '0'], ['部分缺失或不符', '50'], ['未交付或完全不符', '100']], en: [['Delivered as agreed', '0'], ['Partly missing or not as agreed', '50'], ['Not delivered, or not at all as agreed', '100']] };
const USE = { zh: { personal: '个人使用', commercial: '商用', exclusive: '独占' }, en: { personal: 'Personal', commercial: 'Commercial', exclusive: 'Exclusive' } }, HOW = { zh: { hand: '手工', ai: '可以使用 AI' }, en: { hand: 'By hand', ai: 'AI may be used' } };
export const USES = Object.keys(USE.zh), HOWS = Object.keys(HOW.zh);
const L = { zh: { must: '必备元素', rev: n => `修改：每段 ${n} 次`, over: '超出后', use: '用途', how: '制作方式', grant: '交稿时附一份 Zikaron 授权，写明上述用途。', all: '全部阶段', st: s => `${s.name}：${s.price} USDC，${s.days} ${brief() ? '分钟' : '天'}内交付`, sep: '，', dot: '。', col: '：' }, en: { must: 'Must include', rev: n => `Revisions: ${n} per stage`, over: 'beyond that', use: 'Use', how: 'Made', grant: 'A Zikaron authorization for the use above comes with the final delivery.', all: 'All stages', st: s => `${s.name}: ${s.price} USDC, delivered within ${s.days} ${brief() ? 'minutes' : 'days'}`, sep: ', ', dot: '.', col: ': ' } };
/* 条款表写进每一段：每一段是单独的一案，判官只看得到那一段的条款 */
export function sheetText(d, lang) { const t = L[lang], s = d.sheet; if (!USE[lang][s.use] || !HOW[lang][s.how]) throw new Error('sheet'); const out = [`${t.must}${t.col}${plain(s.must)}`, t.rev(s.revise) + (s.over ? `${t.sep}${t.over} ${plain(s.over)}` : '') + t.dot, `${t.use}${t.col}${USE[lang][s.use]}${t.dot}`, `${t.how}${t.col}${HOW[lang][s.how]}${t.dot}`]; if (s.grant) out.push(t.grant); out.push(FIX[lang].stage); out.push(`${t.all}${t.col}`, ...d.stages.map((x, i) => `${i + 1}. ${t.st({ ...x, name: plain(x.name) })}`)); return out.join('\n'); }
/* 条款表照 sheetText 的写法读回来；读不出就整段当说明 */
const esc = s => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
export function sheetOf(text) {
  for (const lang of ['zh', 'en']) {
    const t = L[lang], [r0, r1] = t.rev('\u0001').split('\u0001'), key = (o, v) => Object.keys(o).find(k => o[k] === v);
    const m = new RegExp(`^([\\s\\S]*)\\n\\n${esc(t.must + t.col)}([\\s\\S]*?)\\n${esc(r0)}(\\d+)${esc(r1)}(?:${esc(t.sep + t.over)} (.*))?${esc(t.dot)}\\n${esc(t.use + t.col)}(.*)${esc(t.dot)}\\n${esc(t.how + t.col)}(.*)${esc(t.dot)}\\n(${esc(t.grant)}\\n)?(${esc(FIX[lang].stage)}\\n)?${esc(t.all + t.col)}\\n[\\s\\S]*$`).exec(text);
    if (m) return { about: m[1], sheet: { must: m[2], revise: +m[3], over: m[4] || '', use: key(USE[lang], m[5]) || 'personal', how: key(HOW[lang], m[6]) || 'hand', grant: !!m[7], stage: !!m[8] } };
  }
  return { about: text, sheet: null };
}
/* 两位小数的钱，不经浮点 */
const cents = v => { const [a, b = ''] = String(v || '0').split('.'); return BigInt(a || 0) * 100n + BigInt((b + '00').slice(0, 2)); }, money = n => `${n / 100n}` + (n % 100n ? '.' + String(n % 100n).padStart(2, '0').replace(/0$/, '') : '');
export const plus = (a, b) => money(cents(a) + cents(b)), minus = (a, b) => money(cents(a) - cents(b));
/* 寄送的话写进交付说明：判官看条款，不看机器读的那几行 */
const lands = lang => { const n = new Intl.DisplayNames([lang === 'zh' ? 'zh-CN' : 'en'], { type: 'region' }); return (l, rest) => l.map(c => c === '*' ? (lang === 'zh' ? rest ? '其余国家和地区' : '全球' : rest ? 'all other countries' : 'worldwide') : n.of(c.split('-')[0])).join(lang === 'zh' ? '、' : ', '); };
const leaves = (tiers, from) => tiers.some(t => t.to.some(c => c === '*' || c.split('-')[0] !== from.split('-')[0]));
export const abroad = leaves;
function sending(t, d, lang) { const n = lands(lang)(t.to, t.to.length > 1 || d.freight.length > 1), out = leaves(d.freight, d.from), free = t.postage === '0'; return lang === 'zh' ? `寄往：${n}。${free ? '包邮' : `价格已含运费 ${t.postage} USDC`}。${out ? d.duty === 'paid' ? '目的地进口关税已含在价格内。' : '目的地进口关税由买家承担。' : ''}` : `Ships to: ${n}. ${free ? 'Free shipping.' : `The price includes ${t.postage} USDC freight.`}${out ? d.duty === 'paid' ? ' Import duties at the destination are included.' : ' Import duties at the destination are paid by the buyer.' : ''}`; }
/* 固定条文：卖家只选选项，字由这里写进交付说明。天数与约法一致：3 天给地址，7 天寄出，3 天核对 */
const FIX = { zh: { back: n => (n ? `签收后 ${n} 天内可无理由退货，寄回运费由买家承担。` : '不支持无理由退货。') + '商品与描述不符的，买家在确认期限内提出，卖家 3 天内提供退货地址，买家 7 天内寄出，卖家收到后 3 天内核对并退款。', file: '交付后不退款，文件无法打开或与描述不符的除外。', use: u => `使用范围：${USE.zh[u]}。`, stage: '已确认的阶段不退款；买家可以不进行下一阶段。', head: '退货：', head2: '退款：' },
  en: { back: n => (n ? `Returns without a reason are accepted within ${n} days of receipt; the buyer pays the return shipping.` : 'Returns without a reason are not accepted.') + ' If the item is not as described, the buyer says so within the confirmation period, the seller gives a return address within 3 days, the buyer ships it within 7 days, and the seller checks it and refunds within 3 days of receiving it.', file: 'No refund after delivery, unless the file cannot be opened or is not as described.', use: u => `Use: ${USE.en[u]}.`, stage: 'A confirmed stage is not refunded; the buyer may stop before the next one.', head: 'Returns: ', head2: 'Refunds: ' } };
export const returnsText = (n, lang) => FIX[lang].back(n), filesText = lang => FIX[lang].file, stagesText = lang => FIX[lang].stage;
const fixed = (d, lang) => d.kind === 'goods' && d.returns !== undefined ? FIX[lang].head + FIX[lang].back(d.returns) : d.kind === 'digital' && d.use ? FIX[lang].head2 + FIX[lang].file + (lang === 'zh' ? '' : ' ') + FIX[lang].use(d.use) : null;
const SENT = /(?:(?:^|\n\n)(?:寄往：|Ships to: |退货：|Returns: |退款：|Refunds: )[^\n]*)+$/;
/* 从交付说明里读回选了什么 */
export function chosen(t) { const back = /(?:^|\n)(?:退货：|Returns: )([^\n]*)/.exec(t || '')?.[1], use = /(?:使用范围：|Use: )([^。.\n]+)/.exec(/(?:^|\n)(?:退款：|Refunds: )[^\n]*/.exec(t || '')?.[0] || '')?.[1]; return { returns: back === undefined ? undefined : +(/^(?:签收后 |Returns without a reason are accepted within )(\d+)/.exec(back)?.[1] || 0), use: use && (Object.keys(USE.zh).find(k => USE.zh[k] === use || USE.en[k] === use)) }; }
/* 交付说明里卖家自己写的那段：去掉 Eravon 加的期限一行与寄送的话 */
export const bare = t => (t || '').split(/\n\n/).slice(1).join('\n\n').replace(SENT, '').trim();
/* 一种组合在链上的全名：交易内核逐字核对，多一个字就不收 */
export const partTitle = (title, values, postage, lang) => title + (values.length ? ' · ' + values.join(' / ') : '') + (postage && postage !== '0' ? lang === 'zh' ? ` · 含运费 ${postage} USDC` : ` · incl. freight ${postage} USDC` : '');
export const PARTS = 64;
/* d：表单。
   options [{name, values}] 与 variants [{picks, price, limit, sold, pic}]：规格与每一种的价格、还能卖几件；
   freight [{to, postage}]：各档寄往哪里、运费多少；quote：只给一位买家的报价编号，只卖一单，不进店面。
   ctx：{ lang, root, panel: [{kind, address, label}], chains, origin, name } */
export async function pack(d, { lang = 'zh', root, panel, chains, origin, name = 'nedavah' }) {
  const imgs = d.images.map((f, i) => ({ path: `images/img-${i + 1}.jpg`, name: `img-${i + 1}.jpg`, sha: f.sha, data: f.data })), refs = imgs.length ? '\n\n```eravon.goods-refs/1\n' + imgs.map(f => `image ${f.sha} ${f.name}`).join('\n') + '\n```' : '', title = plain(d.title).replace(/\n/g, ' '), about = plain(d.about);
  const ladder = (d.ladder || LADDER[lang]).map(([name, pct]) => ({ name: plain(name), pct: String(pct) })), com = d.kind === 'commission', cat = com ? 'services/design' : leaf(d.category), block = (...more) => ['```akhuzan.market/1', 'item ' + d.id, 'category ' + cat, ...(com || d.category.includes('/') ? [] : ['broad 1']), ...(d.kind === 'goods' ? d.from ? ['ship-from ' + d.from] : [] : ['delivery digital']), ...more, ...(d.quote ? ['quote ' + d.quote] : []), '```'].join('\n');
  /* 块里写总数：已接的加还能接的；Eravon 那边写还能接几单 */
  const held = n => n ? { limitOrders: true, maxOrders: n } : {}, most = (n, sold) => n || n === 0 ? ['limit ' + (n + (sold || 0))] : [], same = { ...lap('t2', d.confirm), openWindow: brief() ? 1200 : 172800, ladder }, one = d.quote ? 1 : d.limit; let drafts;
  if (com) drafts = d.stages.map((s, i) => ({ ...same, ...held(one), name: `${title} · ${plain(s.name)}`, key: `${d.id}.p${i + 1}`, group: d.id, price: String(s.price), ...lap('t1', s.days), description: `${about}\n\n${sheetText(d, lang)}\n\n${block(...(d.quote ? [] : ['title ' + title]), ...most(one, d.sold))}${i ? '' : refs}`, deliveryNote: plain(s.note) || plain(s.name), seriesId: d.series, stage: String(i + 1), stages: String(d.stages.length) }));
  else {
    const goods = d.kind === 'goods' && d.freight?.length, tiers = goods ? d.freight : [null], opts = d.options || [], rows = opts.length ? d.variants : [{ picks: [], price: d.price, limit: one, sold: d.sold }], many = !d.quote && (opts.length > 0 || tiers.length > 1), idOf = (r, n) => `${r.picks.join('.') || 0}-${n + 1}`, all = tiers.flatMap((_, n) => rows.map(r => idOf(r, n)));
    drafts = tiers.flatMap((t, n) => rows.filter(r => r.limit !== 0).map(r => {
      const postage = t?.postage || '0', values = r.picks.map((k, i) => opts[i].values[k - 1]), full = many ? partTitle(title, values, postage, lang) : title;
      return { ...same, ...held(r.limit), name: full, key: d.quote ? d.id : `${d.id}.${idOf(r, n)}`, group: d.id, ...(d.kind === 'digital' ? { digital: true } : {}), price: plus(r.price, postage), ...lap('t1', d.days), buyerMayOpen: false,
        description: `${about}\n\n${block(...(many ? ['title ' + title, ...opts.map(o => `option ${o.name}=${o.values.join('|')}`), 'part ' + idOf(r, n), 'parts ' + all.join(' '), ...(r.pic ? ['pic ' + r.pic] : [])] : []), ...(t ? ['serves ' + t.to.join(' '), ...(postage !== '0' ? ['postage ' + postage] : []), ...(d.elsewhere === 'ask' ? ['elsewhere ask'] : []), ...(leaves(d.freight, d.from) ? ['duty ' + (d.duty === 'paid' ? 'paid' : 'buyer')] : [])] : []), ...most(r.limit, r.sold))}${refs}`,
        deliveryNote: [plain(d.note) || title, fixed(d, lang), t && sending(t, d, lang)].filter(Boolean).join('\n\n') };
    }));
  }
  const doc = { v: 'eravon.goods.bundle/2', whole: true, from: { name, url: /^https:/.test(origin) ? origin : 'https://nedavah.example' }, chains: [...chains].sort((a, b) => a - b), token: 'USDC', candidates: panel.map(a => ({ kind: a.kind, address: a.address, label: a.label.slice(0, 40) })), drafts, files: imgs.map(f => ({ path: f.path, sha256: f.sha, bytes: f.data.length })) };
  const json = te.encode(canon(doc)), print = await sha(json); return { name: `nedavah-${d.id}.zip`, print, data: zip([{ name: 'bundle.json', data: json }, ...imgs.map(f => ({ name: f.path, data: f.data }))]) };
}
/* 链上现在写的，变回一张填好的表。copy：另立一件，从零计数 */
export function formOf(c, copy) {
  const title = c.title, own = t => { const x = bare(t); return x === title ? '' : x; }, day = s => Math.max(1, Math.round((s || 0) / lapse.secs)), com = c.phases.length > 1, kind = com ? 'commission' : c.how === 'digital' ? 'digital' : 'goods', left = (max, sold) => max === null || max === undefined ? undefined : Math.max(0, max - sold) || (copy ? undefined : 0);
  const d = { id: copy ? newItem() : c.item, kind, title, about: c.description, images: c.images.map(x => x.sha256), chains: c.chains, confirm: day(c.confirmWindow), ladder: c.tiers.map(t => [t.note, t.bps / 100]), series: !copy && c.series || '0x' + hex(crypto.getRandomValues(new Uint8Array(32))) };
  if (com) { const { about, sheet } = sheetOf(c.description); return Object.assign(d, { about, limit: left(c.limit, c.opened), stages: c.phases.map(p => ({ name: p.title, price: p.price, days: day(p.deliveryWindow), note: (x => x === p.title ? '' : x)(own(p.delivery)) })), ...(sheet && { sheet }) }); }
  Object.assign(d, { category: c.broad ? c.category : `${c.category}/${c.sub}`, days: day(c.deliveryWindow), note: own(c.delivery), ...chosen(c.delivery) }); const net = p => minus(p.price, p.freight?.postage || '0');
  if (kind === 'goods') { const f = new Map(); for (const p of c.parts) if (p.freight && !f.has(p.tier)) f.set(p.tier, p.freight); if (!f.size && c.freight) f.set(1, c.freight); Object.assign(d, { from: c.shipFrom || undefined, freight: [...f].sort((a, b) => a[0] - b[0]).map(([, x]) => ({ to: x.serves, postage: x.postage || '0' })), elsewhere: c.elsewhere === 'ask' ? 'ask' : 'no', duty: c.duty || 'buyer' }); }
  if (c.options.length) { const seen = new Map(); for (const p of c.parts) if (!seen.has(p.option)) seen.set(p.option, { picks: p.picks, price: net(p), limit: left(p.limit, p.optionOpened), pic: p.pic || undefined }); Object.assign(d, { options: c.options, variants: [...seen.values()].filter(v => !(copy && v.limit === 0)) }); }
  else { const p = c.parts[0] || c; Object.assign(d, { price: net(p), limit: left(p.limit, c.opened) }); } return d;
}
/* 再上架时每一种已卖了几件；规格改了名的从零数起 */
export function soldOf(c, options) { const same = JSON.stringify(c.options) === JSON.stringify(options || []), m = new Map(c.parts.map(p => [p.picks.join('.'), p.optionOpened])); return { all: c.opened, of: picks => same ? m.get(picks.join('.')) || 0 : 0 }; }
/* 付款链接。back：付完回到本站，要有正式域名的 https 才认；ship：要不要收货地址 */
export function payHref(link, { count = 1, ship, back } = {}) {
  const m = /^eravon:\/\/open\?e=([\w-]+)$/.exec(link || ''); if (!m) return null; let b = ''; if (back && /^https:\/\/[^/]+\.[a-z]{2,}\//i.test(back)) b = '&back=' + btoa(back).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  return `eravon://launch?e=${m[1]}${b}${count > 1 ? '&n=' + count : ''}${ship === undefined ? '' : ship ? '&ship=1' : '&ship=0'}`;
}
