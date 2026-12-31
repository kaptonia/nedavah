// 样张里代替 Zikaron 网页端：照它的参数收、照它的参数回，写入交给控制台去办。
const q = new URLSearchParams(location.search), at = document.getElementById('at'), no = document.getElementById('no'), room = `http://localhost:${+location.port + 1}/`;
const back = q.get('back') && atob(q.get('back').replace(/-/g, '+').replace(/_/g, '/')), site = location.origin.replace('zikaron.', ''); history.replaceState(null, '', '/');
const ask = async (verb, o) => { const r = await fetch(room + verb, { method: 'POST', body: JSON.stringify(o) }), j = await r.json(); if (!r.ok) throw new Error(j.error?.message || verb); return j; };
const el = (t, x, on) => { const e = document.createElement(t); if (x) e.textContent = x; if (on) e.onclick = async () => { e.disabled = true; no.textContent = ''; try { await on(); } catch (x) { no.textContent = x.message; e.disabled = false; } }; at.append(e); return e; };
const home = o => { if (!back || new URL(back).origin !== site) { no.textContent = '没有可以回去的地址'; return; } const u = new URL(back); for (const [k, v] of Object.entries(o)) u.searchParams.set('zikaron_' + k, v); location.href = u; };
const root = localStorage.getItem('root'), what = q.get('do');
if (what === 'identity') {
  const i = el('input'); i.name = 'name'; i.placeholder = '名字'; el('button', '新建身份', async () => { const r = (await ask('identity', { name: i.value })).root; localStorage.setItem('root', r); home({ status: 'done', identity: r }); });
} else if (what === 'link') {
  const lines = q.getAll('consent'), accounts = q.getAll('account').map(a => [a.slice(0, a.indexOf(':')), a.slice(a.indexOf(':') + 1)]), l = el('ul'); for (const x of [...lines, ...accounts.map(a => a.join(' '))]) l.append(Object.assign(document.createElement('li'), { textContent: x }));
  el('button', '写入并上链', async () => { const r = root || lines[0]?.split(':')[1]; for (const line of lines) await ask('link', { root: r, line }); for (const [platform, handle] of accounts) await ask('account', { root: r, platform, handle }); home({ status: 'done', identity: r, tx: '0x' + '0'.repeat(64) }); });
} else el('p', '这一步在样张里没有代替的页面。');
if (back) el('button', '回到站点', () => home({ status: 'cancelled' }));
