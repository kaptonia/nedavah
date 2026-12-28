// 样张作品的封面：几层起伏的地形、一轮日月，配色与走势由名字决定。
import { createHash } from 'node:crypto';
const SETS = [['#f6e3bd', '#e8b36a', '#b9743a', '#5f3b22', '#fff6e2'], ['#e9dcc7', '#c9a57a', '#8a6242', '#3d2b20', '#f7efe2'], ['#d9e0d2', '#a9b48e', '#6c7a55', '#333d2b', '#fbf3dc'], ['#f3d9c6', '#d98e6a', '#9c4f3c', '#472521', '#ffeeda'], ['#d6dce3', '#9aa9b8', '#5c6d80', '#28323e', '#fbf1d6'], ['#efe2ce', '#d2b48c', '#7d6b8a', '#3a3047', '#ffe9c4']];
export function art(name) {
  const h = createHash('sha256').update(name).digest(), r = i => h[i % 32] / 255, [sky, a, b, c, sun] = SETS[h[0] % SETS.length], W = 960, H = 540, hill = (y, amp, s, f) => { let d = `M0 ${H}`; for (let x = 0; x <= W; x += 24) d += ` L${x} ${(y + Math.sin(x / (90 + 160 * r(s)) + r(s + 1) * 6) * amp + Math.sin(x / (40 + 60 * r(s + 2))) * amp * .35).toFixed(1)}`; return `<path d="${d} L${W} ${H}Z" fill="${f}"/>`; };
  const sx = 160 + 640 * r(3), sy = 110 + 130 * r(4), sr = 46 + 40 * r(5); return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}"><rect width="${W}" height="${H}" fill="${sky}"/><circle cx="${sx}" cy="${sy}" r="${sr}" fill="${sun}"/>${h[6] % 2 ? `<circle cx="${sx}" cy="${sy}" r="${sr + 26}" fill="none" stroke="${sun}" stroke-width="3" opacity=".6"/>` : ''}${hill(300 + 40 * r(7), 34, 8, a)}${hill(370 + 30 * r(9), 30, 11, b)}${hill(450 + 20 * r(12), 20, 14, c)}</svg>`;
}
