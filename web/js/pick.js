/* 站上的推荐算法，全文就是这一份。它在读者自己的设备上运行，只用交给它的两样东西：
   works：站上公开的目录，每件有 id、root（作者）、authorName、title、line、topics、kind、platform、published、added
   at：   这台设备上知道的事
     now 秒，day 日期，dice 这台设备的骰子，size 要几件
     rule {yes, no, kinds} 读者写的兴趣：想看的只对标题、简介和主题，不对作者的名字；不看的也对名字；seen [[作品, 时刻, 作者, 主题]] 打开过的；not [作品] 说过不感兴趣的
     subs [{root, project}] 订阅的作者与项目；supports [作者] 单次支持过的；saves、likes [作品] 自己收藏、点赞的
     authors [{root, name, backs}] 站上的作者，backs 是他公开支持的人；projects [{id, root, works}] 项目
   交回排好的 [{id, why}]。why 是写在作品下面的理由：一句话，或 [种类, 对象]。
   不看：支持的金额与人数、一件作品有多少人赞、停留时长、作者开没开店。没有付费的位置。 */
export function rank(works, at) {
  /* 「不看视频」这样的，按作品的形式认 */
  const FORMS = { video: '视频 长视频 video videos', short: '视频 短视频 video videos short shorts', article: '文章 长文 article articles essay essays', track: '音乐 歌曲 music song songs', repo: '代码 开源 仓库 code repo repos', artwork: '插画 绘画 illustration illustrations artwork artworks' };
  const DAY = 86400, { now, day, dice, size, rule } = at, by = w => w.root || w.platform + ':' + (w.handle || w.id);
  const roll = t => { let h = 2166136261; for (let i = 0; i < t.length; i++) { h ^= t.charCodeAt(i); h = Math.imul(h, 16777619); } return (h >>> 0) / 4294967296; };
  const hidden = new Set(at.not), opened = new Set(at.seen.map(s => s[0])), says = w => [w.title, w.line || '', (w.topics || []).join(' ')].join(' ').toLowerCase(), hay = w => says(w) + ' ' + [w.authorName || '', w.handle || '', FORMS[w.kind] || ''].join(' ').toLowerCase();
  const pool = works.filter(w => !hidden.has(w.id) && !rule.no.some(x => fits(x, hay(w)))), age = w => Math.max(0, now - (w.published || w.added)) / DAY;

  /* 一、订阅的：每位作者、每个项目每天都有一件，没看过的先来，新的先来；都看过了，就轮一件旧的 */
  const inProject = new Map(at.projects.map(p => [p.id, new Set(p.works)])), kept = [];
  for (const s of at.subs) {
    const own = pool.filter(w => s.project ? inProject.get(s.project)?.has(w.id) : w.root === s.root).sort((a, b) => b.added - a.added), fresh = own.filter(w => !opened.has(w.id));
    const w = fresh[0] || own[Math.floor(roll((s.project || s.root) + day) * own.length)]; if (w) kept.push([roll(w.id + day + dice), { id: w.id, by: by(w), why: s.project ? ['subProject', s.project] : ['sub', s.root] }]);
  }
  kept.sort((a, b) => a[0] - b[0]);

  /* 二、合口味的：每样各加一点分，分最高的那一样就是写出来的理由 */
  const names = new Map(at.authors.map(a => [a.root, a])), near = new Set([...at.subs.map(s => s.root), ...at.supports]), via = new Map(); for (const r of near) for (const b of names.get(r)?.backs || []) if (!near.has(b) && !via.has(b)) via.set(b, r);
  const saved = new Set(at.saves), liked = new Set(at.likes), taste = new Map(), from = new Map(), habit = new Map(), like = (t, n, k) => { taste.set(t, (taste.get(t) || 0) + n); if (!from.has(t)) from.set(t, k); };
  for (const w of works) for (const t of w.topics || []) if (saved.has(w.id)) like(t, 1, 'topic'); for (const w of works) for (const t of w.topics || []) if (liked.has(w.id) && !saved.has(w.id)) like(t, .6, 'likedTopic');
  for (const [, when, who, topics] of at.seen) { const f = .5 ** ((now - when) / DAY / 14); habit.set(who, (habit.get(who) || 0) + f); for (const t of topics || []) like(t, .3 * f, 'seenTopic'); }
  const good = [];
  for (const w of pool) {
    let s = 0, why = null, most = 0; const add = (n, k) => { if (n > 0) { s += n; if (n > most) { most = n; why = k; } } }, text = says(w);
    let best = 0, said; for (const x of rule.yes) { const f = fits(x, text); if (f > best) { best = f; said = x; } } add(best * 3, ['said', said]);
    if (rule.kinds.includes(w.kind)) { if (rule.yes.length) s += .8; else add(1.2, ['kind', w.kind]); }
    if (near.has(w.root)) add(2, at.subs.some(x => x.root === w.root && !x.project) ? ['sub', w.root] : ['support', w.root]); else if (via.has(w.root)) add(1.6, ['via', via.get(w.root)]);
    let t = 0, top; for (const x of w.topics || []) if ((taste.get(x) || 0) > t) { t = taste.get(x); top = x; } add(Math.min(t, 2) * .5, [from.get(top), top]);
    add(Math.min(habit.get(by(w)) || 0, 2) * .3, ['read', by(w)]);
    if (!s) continue; if (opened.has(w.id)) s *= .25; s += .5 * .5 ** (age(w) / 30); s *= .8 + .4 * roll(w.id + day + dice); good.push([s, { id: w.id, by: by(w), why }]);
  }
  good.sort((a, b) => b[0] - a[0] || (a[1].id < b[1].id ? -1 : 1));

  /* 三、兴趣之外的：按人轮，一人一件，新来的与久不见的机会一样 */
  const turn = [...at.authors].map(a => [roll(a.root + day + dice), a.root]).sort((a, b) => a[0] - b[0]).flatMap(([, r]) => { const c = pool.filter(w => w.root === r && !opened.has(w.id)); return c.length ? [{ id: c[Math.floor(roll(r + day) * c.length)].id, by: r, why: ['turn'] }] : []; });

  /* 合成一批：每五件里至多两件是订阅的，一件是兴趣之外的，其余合口味；同一位作者至多两件 */
  const out = [], had = new Set(), count = new Map(), lines = { sub: kept.map(x => x[1]), good: good.map(x => x[1]), turn }, next = k => { for (let x; (x = lines[k].shift());) if (!had.has(x.id) && (count.get(x.by) || 0) < 2) return x; };
  while (out.length < size) { const i = out.length % 5, x = (i === 0 || i === 2) && next('sub') || i === 4 && next('turn') || next('good') || next('turn') || next('sub'); if (!x) break; had.add(x.id); count.set(x.by, (count.get(x.by) || 0) + 1); out.push({ id: x.id, why: x.why }); }
  /* 目录还小的时候，补上最近加进来的 */
  for (const w of [...pool].sort((a, b) => b.added - a.added)) { if (out.length >= Math.min(size, 12)) break; if (!had.has(w.id) && (count.get(by(w)) || 0) < 2) { had.add(w.id); count.set(by(w), (count.get(by(w)) || 0) + 1); out.push({ id: w.id, why: ['new'] }); } }
  return out;

  /* 一个词与一段文字合不合：整词算 1；中日韩的词，相邻两字有六成在里面算一半 */
  function fits(word, text) { if (text.includes(word)) return 1; if (word.length < 3 || !/[\u3400-\u9fff]/.test(word)) return 0; const b = new Set(); for (let i = 0; i + 2 <= word.length; i++) b.add(word.slice(i, i + 2)); let n = 0; for (const x of b) if (text.includes(x)) n++; return n / b.size >= .6 ? .5 : 0; }
}
