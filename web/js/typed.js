/* 有结构的签名(EIP-712)要签的那 32 字节。只认平平的一层，样张钱包与测试脚本用；真钱包自己会算。 */
export function digest(K, d) {
  const kek = b => K.keccak256(b), te = new TextEncoder(), cat = l => { const o = new Uint8Array(l.reduce((n, x) => n + x.length, 0)); let i = 0; for (const x of l) { o.set(x, i); i += x.length; } return o; };
  const word = (t, v) => t === 'string' ? kek(te.encode(v)) : t === 'bytes32' ? K.unhex(v) : K.unhex(BigInt(v).toString(16).padStart(64, '0')), struct = (name, v) => kek(cat([kek(te.encode(`${name}(${d.types[name].map(f => f.type + ' ' + f.name).join(',')})`)), ...d.types[name].map(f => word(f.type, v[f.name]))]));
  return kek(cat([new Uint8Array([0x19, 1]), struct('EIP712Domain', d.domain), struct(d.primaryType, d.message)]));
}
export const DOMAIN = [['name', 'string'], ['version', 'string'], ['chainId', 'uint256'], ['verifyingContract', 'address']].map(([name, type]) => ({ name, type }));
export async function sign(K, priv, d) { const s = await (await K.lib()).signAsync(digest(K, d), K.unhex(priv), { lowS: true }), h = n => n.toString(16).padStart(64, '0'); return '0x' + h(s.r) + h(s.s) + (27 + s.recovery).toString(16); }
