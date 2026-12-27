// node shots.mjs: each state on a desktop and a phone, light and dark, in one picture per state
import { createRequire } from 'node:module';
const { chromium } = createRequire('/tmp/wisp-qa-pw/')('playwright-core');
const here = new URL('.', import.meta.url), b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' });
const all = { 'a-closed': 'v=a', 'a-open': 'v=a&open', 'a-needs-you': 'v=a&needs', 'b-closed': 'v=b', 'b-open': 'v=b&open' };
for (const [name, s] of Object.entries(all)) {
  const pics = {};
  for (const theme of ['light', 'dark']) for (const [n, width, height] of [['desk', 1280, 800], ['phone', 390, 844], ['small', 320, 640]]) {
    const p = await b.newPage({ viewport: { width, height }, deviceScaleFactor: 2 });
    p.on('pageerror', (e) => console.log(name, e.message));
    await p.goto(`${new URL('index.html', here)}?${s}&theme=${theme}&bare`);
    const over = await p.evaluate(() => [document.documentElement.scrollWidth - innerWidth, document.querySelector('.foot').getBoundingClientRect().bottom - innerHeight]);
    if (over.some((x) => x > 0)) console.log(name, theme, n, 'over', over);
    pics[n + theme] = (await p.screenshot()).toString('base64'); await p.close();
  }
  const p = await b.newPage({ viewport: { width: 1660, height: 1660 } });
  const i = (k, w) => `<img src="data:image/png;base64,${pics[k]}" style="width:${w}px;border-radius:14px;display:block">`;
  await p.setContent(`<body style="margin:0;background:#8b8f94;padding:20px"><div style="display:grid;grid-template-columns:1236px 364px;gap:20px;align-items:center;padding:12px;background:#8b8f94;width:max-content">${i('desklight', 1236)}${i('phonelight', 364)}${i('deskdark', 1236)}${i('phonedark', 364)}</div>`);
  await p.locator('body > div').screenshot({ path: new URL(`${name}.png`, here).pathname }); await p.close();
}
await b.close();
