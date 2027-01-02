/* 应用里往下拉就重读：内容跟着手往下让，空处一个细圆环。填了字的页、会话页、弹层开着时不拉 */
import { el } from './util.js';
const FAR = 66, MAX = 110;
export function pull(host, again) {
  const ring = el('div', { class: 'ring', 'aria-hidden': 'true' }); host.before(ring); ring.innerHTML = '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" pathLength="100"/></svg>'; const arc = ring.querySelector('circle'); let y0 = null, x0 = 0, d = 0, on = false, busy = false;
  const put = (v, soft) => { d = v; host.classList.toggle('let', !!soft); ring.classList.toggle('let', !!soft); /* 用 top 挪：transform 会让页里钉在屏底的键跟着跑 */ host.style.top = v ? v + 'px' : ''; ring.style.height = v + 'px'; ring.style.opacity = Math.min(1, v / 40); if (!busy) arc.style.strokeDasharray = `${Math.min(92, v / FAR * 92)} 100`; };
  const can = e => !busy && e.touches.length === 1 && scrollY <= 0 && !document.querySelector('.mask,.pop') && !document.body.classList.contains('chatting') && ![...host.querySelectorAll('.page:not(.gone) :is(.inp,.ta)')].some(i => i.value !== i.defaultValue || i === document.activeElement) && !e.target.closest?.('.topics,.tools,.rail,input,textarea');
  addEventListener('touchstart', e => { y0 = can(e) ? e.touches[0].clientY : null; x0 = e.touches[0].clientX; on = false; }, { passive: true });
  addEventListener('touchmove', e => { if (y0 === null) return; const m = e.touches[0].clientY - y0, n = Math.abs(e.touches[0].clientX - x0); if (!on) { if (m < -4 || n > 10 && n > m) return void (y0 = null); if (m < 8) return; on = true; } e.preventDefault(); put(Math.max(0, Math.min(MAX, (m - 8) * .5))); }, { passive: false });
  const end = async () => { if (!on) { y0 = null; return; } on = false; y0 = null; if (d < FAR) return put(0, true); busy = true; ring.classList.add('go'); arc.style.strokeDasharray = '26 100'; put(54, true); const t = Date.now(); try { await again(); } finally { await new Promise(r => setTimeout(r, Math.max(0, 450 - (Date.now() - t)))); busy = false; ring.classList.remove('go'); put(0, true); } };
  addEventListener('touchend', end); addEventListener('touchcancel', end);
}
