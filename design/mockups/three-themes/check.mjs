// Every word at 4.5:1 on all it is drawn on: Glass over a white and a black desktop, Horizon at each colour of its sky.
import { THEMES } from './themes.js'
const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16))
const lum = (c) => c.map((v) => { const x = v / 255; return x <= .04045 ? x / 12.92 : ((x + .055) / 1.055) ** 2.4 }).reduce((s, x, i) => s + x * [.2126, .7152, .0722][i], 0)
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + .05) / (y + .05) }
const over = (top, a, under) => top.map((x, i) => x * a + under[i] * (1 - a))
let pairs = 0, bad = 0
for (const k of ['glass', 'horizon', 'fern']) for (const m of ['light', 'dark']) {
  const p = THEMES[k][m], on = ['bg', 'side', 'up', 'hov'].map((b) => [b, rgb(p[b])])
  if (p.glass) for (const [w, d] of [['white', [255, 255, 255]], ['black', [0, 0, 0]]]) for (const b of ['bg', 'side']) on.push([`${b} over ${w}`, over(rgb(p[b]), p.glass[b], d)])
  if (p.sky) for (const s of p.sky) { const c = rgb('#' + s); on.push([`sky ${s}`, c], [`sky ${s} veiled`, over(rgb(p.veil), parseInt(p.veil.slice(7), 16) / 255, c)]) }
  let min = 99
  const c = (f, b, name) => { pairs++; const r = ratio(rgb(p[f]), b); min = Math.min(min, r); if (r < 4.5) { bad++; console.log(k, m, f, 'on', name, r.toFixed(2)) } }
  for (const [name, b] of on) for (const f of ['ink', 'mut', 'ask', 'run', 'fin', 'bad']) c(f, b, name)
  c('on', rgb(p.main), 'main')
  console.log(k.padEnd(8), m.padEnd(6), 'lowest', min.toFixed(2))
}
console.log(pairs, 'pairs,', bad, 'under 4.5:1'); process.exitCode = bad ? 1 : 0
