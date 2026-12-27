// node shots.mjs: each option with no calls, with + pressed and with calls going on, a desktop and a phone, light and dark
import { createRequire } from 'node:module';
const { chromium } = createRequire('/tmp/wisp-qa-pw/')('playwright-core');
const here = new URL('.', import.meta.url), b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' });
const shot = async (v, s, theme, width, height) => {
  const p = await b.newPage({ viewport: { width, height }, deviceScaleFactor: 2 });
  p.on('pageerror', (e) => console.log(v, s, e.message));
  await p.goto(`${new URL('index.html', here)}?v=${v}&s=${s}&theme=${theme}`);
  const over = await p.evaluate(() => [...document.querySelectorAll('main *')].filter((e) => e.getBoundingClientRect().right > innerWidth + 1).length);
  if (over) console.log(v, s, theme, width, 'past the edge:', over);
  const x = (await p.screenshot()).toString('base64'); await p.close(); return x;
};
const sheet = async (name, cells, cols) => {
  const p = await b.newPage({ viewport: { width: 2100, height: 1500 } });
  await p.setContent(`<body style="margin:0"><div style="display:grid;grid-template-columns:${cols};gap:14px 20px;padding:16px;background:#8b8f94;width:max-content;font:600 15px -apple-system;color:#fff">${cells.map(([t, w, i]) => `<div><div style="margin:0 0 8px">${t}</div><img src="data:image/png;base64,${i}" style="width:${w}px;border-radius:12px;display:block"></div>`).join('')}</div>`);
  await p.locator('body > div').screenshot({ path: new URL(`${name}.png`, here).pathname }); await p.close();
};
for (const v of ['a', 'b', 'c']) for (const theme of ['light', 'dark']) {
  const cells = [];
  for (const [s, t] of [['none', 'No calls'], ['new', '+ pressed on a call'], ['calls', 'Calls, with some going on']])
    cells.push([t, 900, await shot(v, s, theme, 1100, 720)], ['', 276, await shot(v, s, theme, 390, 832)]);
  await sheet(`${v}-${theme}`, cells, '900px 276px');
}
for (const theme of ['light', 'dark']) await sheet(`side-${theme}`, [['Sidebar open', 620, await shot('a', 'side', theme, 740, 477)], ['Sidebar hidden', 620, await shot('a', 'shut', theme, 740, 477)]], '620px 620px');
await b.close();
