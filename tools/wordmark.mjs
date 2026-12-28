// 字标：自己画的几何无衬线小写。一种笔画粗细，n 与 h 同一个拱，d 与 a 同一个圆。改数字重跑：node tools/wordmark.mjs，把结果放进 web/js/mark.js 与 web/icon.svg
const f = n => +n.toFixed(2), W = 13.6, X = 30, B = 92, T = 0, r = (B - X - W) / 2, cy = (X + B) / 2, h = W / 2, rx = 22.2;
const s = d => `<path d="${d}"/>`, p = d => `<path d="${d}" fill="currentColor" stroke="none"/>`;
const stem = (x, y) => s(`M${f(x)} ${y}V${B}`), arch = x => s(`M${f(x)} ${f(cy + 3)}V${f(cy)}A${rx} ${f(r)} 0 0 1 ${f(x + 2 * rx)} ${f(cy)}V${B}`), ring = x => s(`M${f(x + 2 * r)} ${f(cy)}A${f(r)} ${f(r)} 0 1 1 ${f(x)} ${f(cy)}A${f(r)} ${f(r)} 0 1 1 ${f(x + 2 * r)} ${f(cy)}Z`);
const G = {
  n: x => [2 * rx + W, stem(x + h, X) + arch(x + h)], h: x => [2 * rx + W, stem(x + h, T) + arch(x + h)],
  d: x => [2 * r + W, ring(x + h) + stem(x + h + 2 * r, T)], a: x => [2 * r + W, ring(x + h) + stem(x + h + 2 * r, X)],
  e: x => { const a = 47 * Math.PI / 180, c = x + h + r; return [2 * r + W, s(`M${f(x + h)} ${f(cy)}H${f(c + r)}A${f(r)} ${f(r)} 0 1 0 ${f(c + r * Math.cos(a))} ${f(cy + r * Math.sin(a))}`)]; },
  v: x => { const w = 57, k = 14.8, b = 16.4; return [w, p(`M${f(x)} ${X}H${f(x + k)}L${f(x + w / 2)} ${B - 19}L${f(x + w - k)} ${X}H${f(x + w)}L${f(x + w / 2 + b / 2)} ${B}H${f(x + w / 2 - b / 2)}Z`)]; }
};
const GAP = { ne: 10, ed: 8, da: 12, av: 4.5, va: 2.5, ah: 13 }; let x = 0, out = ''; const word = 'nedavah';
[...word].forEach((c, i) => { const [w, g] = G[c](x); out += g; x += w + (GAP[c + word[i + 1]] ?? 0); });
console.log(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${f(x)} 93" fill="none" stroke="currentColor" stroke-width="${W}" role="img" aria-label="Nedavah">${out}</svg>`);
