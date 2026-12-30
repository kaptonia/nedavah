import { el, put, icon, S } from './util.js';
import { title } from './main.js';
import { conf } from './session.js';
export default function (page) { title(S.about.title); put(page, el('div', { class: 'wrap col prose' }, el('h1', {}, S.about.title), S.about.parts.map(p => el('section', { id: p.id }, el('h2', {}, p.h), p.p?.map(t => el('p', {}, t)), p.id === 'projects' && conf.companies && el('p', {}, S.co.about), p.ol && el('ol', {}, p.ol.map(t => el('li', {}, t))), p.links?.map(([t, h]) => el('p', {}, el('a', { href: h, ...(h.startsWith('http') ? { target: '_blank', rel: 'noopener noreferrer' } : {}) }, t, h.startsWith('http') && icon('out', 14)))))))); if (location.hash) document.querySelector(location.hash)?.scrollIntoView(); }
