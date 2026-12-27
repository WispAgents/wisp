// The home page's own behaviour: the field behind its top. The page reads and works without it.
import { CREW, spiritSvg } from './spirits.js';

const root = document.documentElement;
const v = new URL(import.meta.url).search;
const track = (e, p) => { try { window.posthog?.capture?.(e, p); } catch { /* no analytics, no matter */ } };

const light = matchMedia('(prefers-color-scheme: light)');
light.addEventListener('change', () => { root.dataset.theme = light.matches ? 'light' : 'dark'; });
for (const see of document.querySelectorAll('.see')) see.addEventListener('change', (e) => track('site view', { view: e.target.value }));

const plain = (why) => { root.classList.add('no-gl'); track('site field', { did: 'plain', why: String(why).slice(0, 120) }); };
if (navigator.connection?.saveData) plain('save-data');
else import(`./field.js${v}`).then((m) => m.start(CREW, spiritSvg, `/field.json${v}`)).catch((e) => { console.warn(e); plain(e.message); });
