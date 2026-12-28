/* 一条常开的推送。页面说要看什么，变了就告诉它。接上时说明有多久没听着，服务器把那一段补来；隔得太久，让各处重读一遍。 */
import { net } from './util.js';
const want = new Map(), on = new Map(); let ctl, timer, wait = 500, up = false, sig = '', heard = 0, since = 0; const told = new Set();
export const live = {
  /* 订一个主题；交回退订 */
  topic(t) { want.set(t, (want.get(t) || 0) + 1); again(); return () => { const n = want.get(t) - 1; if (n) want.set(t, n); else want.delete(t); again(); }; },
  on(kind, f) { if (!on.has(kind)) on.set(kind, new Set()); on.get(kind).add(f); return () => on.get(kind).delete(f); },
  restart() { sig = ''; again(); }, /* 换页：从这一刻起的都要 */ page() { since = performance.now(); again(); }, get up() { return up; }
};
const say = (k, d) => { for (const f of [...(on.get(k) || [])]) try { f(d); } catch (e) { console.error(e); } };
function again() { clearTimeout(timer); timer = setTimeout(run, 60); }
async function run() {
  const topics = [...want.keys()].sort(), s = topics.join() + '|' + (net.token || ''); if (s === sig && ctl) return; sig = s; if (ctl) heard = performance.now(); ctl?.abort(); ctl = null; if (!topics.length && !net.token) return;
  const mine = ctl = new AbortController(); let quiet;
  try {
    const r = await fetch('/api/live', { method: 'POST', headers: { 'Content-Type': 'application/json', ...(net.token ? { Authorization: 'Bearer ' + net.token } : {}) }, body: JSON.stringify({ topics, ago: Math.round(performance.now() - Math.min(heard, since)) + 300 }), signal: mine.signal }); if (!r.ok) throw 0;
    const rd = r.body.pipeThrough(new TextDecoderStream()).getReader(); let buf = ''; up = true; wait = 500; since = Infinity; heard = performance.now(); say('state', true);
    const beat = () => { clearTimeout(quiet); quiet = setTimeout(() => mine.abort(), 45000); }; beat();
    for (; ;) { const { value, done } = await rd.read(); if (done) break; beat(); heard = performance.now(); buf += value; for (let i; (i = buf.indexOf('\n\n')) >= 0;) { const b = buf.slice(0, i); buf = buf.slice(i + 2); const k = /^event: (.+)$/m.exec(b)?.[1], n = /^id: (\d+)$/m.exec(b)?.[1]; heard = performance.now(); if (n) { if (told.has(n)) continue; told.add(n); if (told.size > 3000) told.delete(told.values().next().value); } const d = /^data: (.*)$/m.exec(b)?.[1]; if (k === 'again') say('again'); else if (k && k !== 'hello') say(k, JSON.parse(d).data); } }
  } catch { } finally { clearTimeout(quiet); }
  if (ctl === mine) { ctl = null; sig = ''; if (up) { up = false; say('state', false); } timer = setTimeout(run, wait); wait = Math.min(wait * 2, 15000); }
}
addEventListener('online', () => { wait = 500; again(); }); document.addEventListener('visibilitychange', () => { if (!document.hidden && !ctl) { wait = 500; again(); } });
