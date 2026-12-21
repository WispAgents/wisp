// The home page's own behaviour: the team file's switches, then the field itself. The page reads and works without it.
import { CREW, spiritSvg } from './spirits.js';

const root = document.documentElement;
const v = new URL(import.meta.url).search;
const track = (e, p) => { try { window.posthog?.capture?.(e, p); } catch { /* no analytics, no matter */ } };

const light = matchMedia('(prefers-color-scheme: light)');
light.addEventListener('change', () => { root.dataset.theme = light.matches ? 'light' : 'dark'; });
if (matchMedia('(hover: none)').matches) document.querySelector('.mouse').textContent = 'Tap one.';

/* each line of the file is a switch, and its spirit comes or goes in the field */
const plan = document.querySelector('#yml .plan');
const was = CREW.map((c) => c.on);
document.querySelectorAll('#yml button').forEach((b, i) => {
  const c = CREW[i];
  b.addEventListener('click', () => {
    c.on = !c.on; b.setAttribute('aria-pressed', c.on);
    dispatchEvent(new CustomEvent('crew', { detail: { i, on: c.on } }));
    const add = CREW.filter((x, j) => x.on && !was[j]).length, gone = CREW.filter((x, j) => !x.on && was[j]).length;
    plan.textContent = add + gone ? `wisp plan: ${add} to add, ${gone} to remove` : 'wisp plan: nothing to change';
    track('site field', { did: 'crew' });
  });
});
document.querySelector('#another').addEventListener('click', () => track('site field', { did: 'blame' }));

const plain = (why) => { root.classList.add('no-gl'); track('site field', { did: 'plain', why: String(why).slice(0, 120) }); };
if (navigator.connection?.saveData) plain('save-data');
else import(`./field.js${v}`).then((m) => m.start(CREW, spiritSvg, `/field.json${v}`)).catch((e) => { console.warn(e); plain(e.message); });
