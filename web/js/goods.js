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
export const CATS = { digital: ['digital/templates', 'digital/courses', 'digital/software'], goods: ['books/book', 'books/stationery', 'books/toys', 'apparel/clothing', 'apparel/bags', 'apparel/accessories', 'home/tableware', 'home/daily', 'home/lighting'] };
export const LADDER = { zh: [['交付与条款相符', '0'], ['部分缺失或不符', '50'], ['未交付或完全不符', '100']], en: [['Delivered as agreed', '0'], ['Partly missing or not as agreed', '50'], ['Not delivered, or not at all as agreed', '100']] };
const USE = { zh: { personal: '个人使用', commercial: '商用', exclusive: '独占' }, en: { personal: 'Personal', commercial: 'Commercial', exclusive: 'Exclusive' } }, HOW = { zh: { hand: '手工', ai: '可以使用 AI' }, en: { hand: 'By hand', ai: 'AI may be used' } };
export const USES = Object.keys(USE.zh), HOWS = Object.keys(HOW.zh);
const L = { zh: { must: '必备元素', rev: n => `修改：每段 ${n} 次`, over: '超出后', use: '用途', how: '制作方式', grant: '交稿时附一份 Zikaron 授权，写明上述用途。', all: '全部阶段', st: s => `${s.name}：${s.price} USDC，${s.days} 天内交付`, sep: '，', dot: '。', col: '：' }, en: { must: 'Must include', rev: n => `Revisions: ${n} per stage`, over: 'beyond that', use: 'Use', how: 'Made', grant: 'A Zikaron authorization for the use above comes with the final delivery.', all: 'All stages', st: s => `${s.name}: ${s.price} USDC, delivered within ${s.days} days`, sep: ', ', dot: '.', col: ': ' } };
/* 条款表写进每一段：每一段是单独的一案，判官只看得到那一段的条款 */
export function sheetText(d, lang) { const t = L[lang], s = d.sheet; if (!USE[lang][s.use] || !HOW[lang][s.how]) throw new Error('sheet'); const out = [`${t.must}${t.col}${plain(s.must)}`, t.rev(s.revise) + (s.over ? `${t.sep}${t.over} ${plain(s.over)}` : '') + t.dot, `${t.use}${t.col}${USE[lang][s.use]}${t.dot}`, `${t.how}${t.col}${HOW[lang][s.how]}${t.dot}`]; if (s.grant) out.push(t.grant); out.push(`${t.all}${t.col}`, ...d.stages.map((x, i) => `${i + 1}. ${t.st({ ...x, name: plain(x.name) })}`)); return out.join('\n'); }
/* d：表单；ctx：{ lang, root, guild: {address, label}, chains, origin, name } */
export async function pack(d, { lang = 'zh', root, guild, chains, origin, name = 'nedavah' }) {
  const imgs = d.images.map((f, i) => ({ path: `images/img-${i + 1}.jpg`, name: `img-${i + 1}.jpg`, sha: f.sha, data: f.data })), refs = imgs.length ? '\n\n```eravon.goods-refs/1\n' + imgs.map(f => `image ${f.sha} ${f.name}`).join('\n') + '\n```' : '', title = plain(d.title).replace(/\n/g, ' '), about = plain(d.about);
  const ladder = (d.ladder || LADDER[lang]).map(([name, pct]) => ({ name: plain(name), pct: String(pct) })), com = d.kind === 'commission', cat = com ? 'services/design' : d.category, block = (...more) => ['```akhuzan.market/1', 'item ' + d.id, 'category ' + cat, ...(d.kind === 'goods' ? [] : ['delivery digital']), 'account ' + root, ...more, '```'].join('\n'), same = { t2: String(d.confirm), openWindow: 172800, ladder, ...(d.limit ? { limitOrders: true, maxOrders: d.limit } : {}) }, most = d.limit ? ['limit ' + (d.limit + (d.sold || 0))] : []; /* 块里写总数：已接的加还能接的；Eravon 那边写还能接几单 */
  const drafts = com ? d.stages.map((s, i) => ({ ...same, name: `${title} · ${plain(s.name)}`, key: `${d.id}.p${i + 1}`, group: d.id, price: String(s.price), t1: String(s.days), description: `${about}\n\n${sheetText(d, lang)}\n\n${block('title ' + title, ...most)}${i ? '' : refs}`, deliveryNote: plain(s.note) || plain(s.name), seriesId: d.series, stage: String(i + 1), stages: String(d.stages.length) }))
    : [{ ...same, name: title, key: `${d.id}.0-1`, group: d.id, ...(d.kind === 'digital' ? { digital: true } : {}), price: String(d.price), t1: String(d.days), description: `${about}\n\n${block(...most, ...(d.kind === 'goods' ? ['ship-from ' + d.from, 'serves ' + d.serves] : []))}${refs}`, deliveryNote: plain(d.note) || title, buyerMayOpen: false }];
  const doc = { v: 'eravon.goods.bundle/2', whole: true, from: { name, url: /^https:/.test(origin) ? origin : 'https://nedavah.example' }, chains: [...chains].sort((a, b) => a - b), token: 'USDC', candidates: [{ kind: 'guild', address: guild.address, label: guild.label.slice(0, 40) }], drafts, files: imgs.map(f => ({ path: f.path, sha256: f.sha, bytes: f.data.length })) };
  const json = te.encode(canon(doc)), print = await sha(json); return { name: `nedavah-${d.id}.zip`, print, data: zip([{ name: 'bundle.json', data: json }, ...imgs.map(f => ({ name: f.path, data: f.data }))]) };
}
/* 付款链接。back：付完回到本站，要有正式域名的 https 才认；ship：要不要收货地址 */
export function payHref(link, { count = 1, ship, back } = {}) {
  const m = /^eravon:\/\/open\?e=([\w-]+)$/.exec(link || ''); if (!m) return null; let b = ''; if (back && /^https:\/\/[^/]+\.[a-z]{2,}\//i.test(back)) b = '&back=' + btoa(back).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  return `eravon://launch?e=${m[1]}${b}${count > 1 ? '&n=' + count : ''}${ship === undefined ? '' : ship ? '&ship=1' : '&ship=0'}`;
}
