// node shots.mjs: each option at a desktop and a phone width, light and dark; then the picked one's states
import { createRequire } from 'node:module';
const { chromium } = createRequire('/tmp/wisp-qa-pw/')('playwright-core');
const here = new URL('.', import.meta.url), b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' });
const shot = async (v, s, theme, width, height) => {
  const p = await b.newPage({ viewport: { width, height }, deviceScaleFactor: 2 });
  p.on('pageerror', (e) => console.log(v, s, e.message));
  await p.goto(`${new URL('index.html', here)}?v=${v}&s=${s}&theme=${theme}`);
  const over = await p.evaluate(() => [...document.querySelectorAll('.pop, .pop *')].filter((e) => { const r = e.getBoundingClientRect(); return r.right > innerWidth + 1 || r.left < -1; }).length);
  if (over) console.log(v, s, theme, width, 'past the edge:', over);
  const x = (await p.screenshot()).toString('base64'); await p.close(); return x;
};
const sheet = async (name, cells, cols) => {
  const p = await b.newPage({ viewport: { width: 2100, height: 1500 } });
  await p.setContent(`<body style="margin:0"><div style="display:grid;grid-template-columns:${cols};gap:14px 20px;padding:16px;background:#8b8f94;width:max-content;font:600 15px -apple-system;color:#fff">${cells.map(([t, w, i]) => `<div><div style="margin:0 0 8px;height:20px">${t}</div><img src="data:image/png;base64,${i}" style="width:${w}px;border-radius:12px;display:block"></div>`).join('')}</div>`);
  await p.locator('body > div').screenshot({ path: new URL(`${name}.jpg`, here).pathname, type: 'jpeg', quality: 88 }); await p.close();
};
for (const v of ['a', 'b', 'c']) for (const theme of ['light', 'dark'])
  await sheet(`${v}-${theme}`, [['Desktop', 1000, await shot(v, 'three', theme, 1100, 680)], ['Phone', 290, await shot(v, 'three', theme, 390, 831)]], '1000px 290px');
for (const v of ['a', 'b', 'c']) {
  const cells = [];
  for (const [s, t] of [['one', 'One task'], ['many', 'Seven tasks'], ['went', 'After Carry on']]) cells.push([t, 620, await shot(v, s, 'light', 1100, 680)]);
  await sheet(`${v}-states`, cells, '620px 620px 620px');
}
await b.close();
