/* 挑一个表情。常用的几排，其余用系统自带的键盘照样能输 */
import { el } from './util.js';
const ALL = '😀 😄 😁 😆 😅 😂 🙂 😉 😊 😍 😘 😋 😎 🤔 🤗 🤩 😌 😴 😮 😢 😭 😤 😡 🥹 🥲 🥳 🙃 🫠 🤯 😇 👍 👎 👏 🙌 🙏 🤝 ✌️ 👌 💪 👀 👋 🫶 ❤️ 🧡 💛 💚 💙 💜 🤍 💔 ✨ ⭐ 🌟 🔥 💡 💯 ✅ ❌ ❗ ❓ 🎉 🎁 🎨 🖌️ ✏️ 📝 📷 🎬 🎵 🎧 🎮 📚 📖 💻 ⚙️ 🔧 🔗 📌 📅 ⏰ 🌸 🌹 🌻 🌿 🍀 🍂 🌲 🌊 ⛰️ 🌙 ☀️ ⛅ 🌧️ ❄️ 🌈 🐱 🐶 🐦 🐟 🦋 🍎 🍜 🍰 ☕ 🍵 🏠 🏙️ 🚲 🚂 ✈️ 🌍 🕯️'.split(' ');
export function emoji(at, pick) {
  document.querySelector('.pop')?.remove(); const p = el('div', { class: 'pop emos', role: 'menu' }, ALL.map(e => el('button', { type: 'button', role: 'menuitem', onclick: () => { shut(); pick(e); } }, e)));
  const shut = () => { p.remove(); removeEventListener('pointerdown', off, true); removeEventListener('keydown', key, true); removeEventListener('resize', shut); }, off = e => { if (!p.contains(e.target)) shut(); }, key = e => { if (e.key === 'Escape') { e.preventDefault(); shut(); } };
  document.body.append(p); const r = at.getBoundingClientRect(), w = p.offsetWidth, h = p.offsetHeight; p.style.left = Math.max(10, Math.min(innerWidth - w - 10, r.left)) + 'px'; p.style.top = (r.bottom + h + 10 > innerHeight && r.top > h + 10 ? r.top - h - 6 : r.bottom + 6) + 'px';
  setTimeout(() => { addEventListener('pointerdown', off, true); addEventListener('keydown', key, true); addEventListener('resize', shut); });
}
