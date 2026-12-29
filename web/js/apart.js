/* 读者自己的推荐算法在这里运行。站点发出这个文件时，不许它联网；它在另一个线程里，读不到页面，也读不到本机存的东西。
   只收目录与这台设备知道的事，只交回排好的编号与理由。 */
'use strict';
self.onmessage = e => {
  try {
    const { code, works, at } = e.data, rank = new Function('"use strict";' + code.replace(/^(\s*)export\s+(?:default\s+)?/gm, '$1') + '\n;if (typeof rank !== "function") throw new Error("没有 rank"); return rank;')(), out = rank(works, at); if (!Array.isArray(out)) throw new Error('rank 应当交回一个数组');
    self.postMessage({ ok: out.slice(0, 200).map(x => typeof x === 'string' ? { id: x } : { id: String(x?.id), why: Array.isArray(x?.why) ? x.why.slice(0, 2).map(String) : x?.why ? String(x.why).slice(0, 60) : null }) });
  } catch (x) { self.postMessage({ bad: String(x?.message || x).slice(0, 300) }); }
};
