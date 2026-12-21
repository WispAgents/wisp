// wisp's own crew spirits (packages/ui/src/home/spirit-shape.ts), as standalone SVG.
const star = (() => { const p = []; for (let i = 0; i < 10; i++) { const a = (Math.PI / 5) * i - Math.PI / 2, r = i % 2 ? 14 : 25; p.push(`${(32 + r * Math.cos(a)).toFixed(1)} ${(36 + r * Math.sin(a)).toFixed(1)}`); } return `M${p.join('L')}Z`; })();
const BODY = {
  flame: 'M31 4c2.5 8.5 9.5 11.5 13.5 18 1.8-2.8 2.2-6 1.6-9.5C52 18 55 25.5 55 33.5 55 47 44.5 57 32 57S9 47 9 33.5c0-7 3-12.5 7.5-16.5-.2 4.2.9 7.3 3 9.6C20.7 17 25 10 31 4z',
  blob: 'M32 12c13.5 0 21.5 9 21.5 22.5S44.5 57 32 57 10.5 48 10.5 34.5 18.5 12 32 12z',
  ghost: 'M13.5 34C13.5 21 22 13 32 13s18.5 8 18.5 21v22l-4.6-4-4.6 4-4.6-4-4.7 4-4.6-4-4.6 4-4.6-4-4.7 4z',
  drop: 'M32 8c8.5 12.5 19.5 22 19.5 33.5a19.5 19.5 0 0 1-39 0C12.5 30 23.5 20.5 32 8z', star,
  bean: 'M21 14.5c9.5-4.5 23 0 27 10.5 5 12.5-1 28-14.5 31.5C21 59.5 11 51 11 38.5c0-10.5 2-20 10-24z',
};
const TOP = { flame: 6, blob: 12, ghost: 13, drop: 8, star: 10, bean: 12 };
const COL = { violet: '#8d7ce6', teal: '#2fb39f', amber: '#e0a52f', rose: '#dd6a82', sky: '#4a9fe6', lime: '#74b548', orange: '#e6843f', indigo: '#6474dd' };
const INK = '#15131c', TRIM = '#26222f', GOLD = '#f3c64f';
const st = `fill="none" stroke="${INK}" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"`;
const EYES = {
  dots: `<circle cx="25" cy="35" r="3.1" fill="${INK}"/><circle cx="39" cy="35" r="3.1" fill="${INK}"/>`,
  happy: `<path d="M21.5 36q3.5-4.5 7 0M35.5 36q3.5-4.5 7 0" ${st}/>`,
  wide: `<circle cx="25" cy="34.5" r="4.6" fill="#fff"/><circle cx="39" cy="34.5" r="4.6" fill="#fff"/><circle cx="25.6" cy="35" r="2.3" fill="${INK}"/><circle cx="39.6" cy="35" r="2.3" fill="${INK}"/>`,
  visor: (a) => `<rect x="17.5" y="30.5" width="29" height="9" rx="4.5" fill="${INK}"/><rect x="20" y="33.6" width="7" height="2.8" rx="1.4" fill="${a}"/>`,
  wink: `<circle cx="25" cy="35" r="3.1" fill="${INK}"/><path d="M35.5 36q3.5-4 7 0" ${st}/>`,
  shut: `<path d="M21.5 35h7M35.5 35h7" ${st}/>`,
};
const MOUTH = { smile: `<path d="M28 43q4 4 8 0" ${st}/>`, grin: `<path d="M27 42.5h10q-.8 5.5-5 5.5t-5-5.5z" fill="${INK}"/>`, o: `<circle cx="32" cy="44.5" r="2.3" fill="${INK}"/>`, cat: `<path d="M27 43q2.5 3 5 0 2.5 3 5 0" ${st}/>`, flat: `<path d="M29 44.5h6" ${st}/>`, none: '' };
const EXTRA = {
  none: () => '', halo: (t) => `<ellipse cx="32" cy="${t - 4}" rx="10.5" ry="3.2" fill="none" stroke="${GOLD}" stroke-width="2.4"/>`,
  antenna: (t, a) => `<path d="M32 ${t + 1}V${t - 7}" stroke="${TRIM}" stroke-width="2"/><circle cx="32" cy="${t - 9}" r="3" fill="${a}" stroke="${TRIM}" stroke-width="1.6"/>`,
  crown: (t) => `<path d="M22.5 ${t + 3}l2-9.5 4.5 5.5 3-8 3 8 4.5-5.5 2 9.5z" fill="${GOLD}" stroke="${TRIM}" stroke-width="1.2" stroke-linejoin="round"/>`,
  headphones: (t) => `<path d="M14.5 36C14.5 ${t - 5} 49.5 ${t - 5} 49.5 36" fill="none" stroke="${TRIM}" stroke-width="3" stroke-linecap="round"/><rect x="10" y="30" width="8" height="12" rx="3.5" fill="${TRIM}"/><rect x="46" y="30" width="8" height="12" rx="3.5" fill="${TRIM}"/>`,
  leaf: (t) => `<path d="M32 ${t + 2}q0-5 2-8" fill="none" stroke="${TRIM}" stroke-width="2"/><path d="M34 ${t - 6}c3-6 10-6 12-4-2 5-8 7-12 4z" fill="#7fc65a" stroke="${TRIM}" stroke-width="1.2"/>`,
  beanie: (t) => `<path d="M16 ${t + 11}c0-11 7-15 16-15s16 4 16 15z" fill="${TRIM}"/><path d="M15 ${t + 11}h34" stroke="${TRIM}" stroke-width="4" stroke-linecap="round"/><circle cx="32" cy="${t - 5}" r="3.6" fill="#fff" stroke="${TRIM}" stroke-width="1.2"/>`,
};
export function spiritSvg(code, shut = false) {
  const [shape, color, eyes, mouth, extra] = code.split('.'); const b = COL[color]; const t = TOP[shape]; const a = `color-mix(in srgb, ${b} 42%, #fff)`; const pale = '#' + [1, 3, 5].map((i) => Math.round(parseInt(b.slice(i, i + 2), 16) * 0.4 + 153).toString(16).padStart(2, '0')).join('');
  void a; const id = `g${color}${shape}`; const behind = extra === 'antenna' || extra === 'leaf'; const ex = EXTRA[extra](t, pale); const ey = shut && eyes !== 'visor' ? EYES.shut : typeof EYES[eyes] === 'function' ? EYES[eyes](pale) : EYES[eyes];
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 -4 64 68" width="256" height="256" aria-hidden="true"><defs><radialGradient id="${id}" cx="38%" cy="30%" r="72%"><stop offset="0" stop-color="${pale}"/><stop offset="1" stop-color="${b}"/></radialGradient></defs>${behind ? ex : ''}<path d="${BODY[shape]}" fill="url(#${id})"/><ellipse cx="24" cy="24" rx="5" ry="3" transform="rotate(-30 24 24)" fill="#fff" opacity=".5"/><ellipse cx="20" cy="41" rx="3" ry="1.8" fill="#ff8fa3" opacity=".6"/><ellipse cx="44" cy="41" rx="3" ry="1.8" fill="#ff8fa3" opacity=".6"/>${ey}${MOUTH[mouth]}${behind ? '' : ex}</svg>`;
}
const rgb = (c) => [1, 3, 5].map((i) => parseInt(COL[c].slice(i, i + 2), 16) / 255);
export const CREW = [
  { name: 'fixer', code: 'flame.teal.dots.smile.none', line: 'harness: claude', on: true },
  { name: 'reviewer', code: 'blob.sky.visor.flat.beanie', line: 'harness: codex', on: true },
  { name: 'docs', code: 'ghost.rose.wink.cat.headphones', line: 'harness: cursor', on: true },
  { name: 'nightly', code: 'star.amber.happy.smile.halo', line: 'harness: opencode', on: false },
  { name: 'release', code: 'drop.violet.wide.o.antenna', line: 'harness: copilot', on: false },
  { name: 'bench', code: 'bean.lime.dots.grin.leaf', line: 'harness: grok', on: false },
  { name: 'triage', code: 'ghost.orange.dots.smile.crown', line: '', on: false },
  { name: 'spare', code: 'flame.indigo.happy.cat.none', line: '', on: false },
].map((c) => ({ ...c, rgb: rgb(c.code.split('.')[1]) }));
