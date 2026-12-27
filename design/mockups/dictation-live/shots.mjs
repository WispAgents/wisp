// node shots.mjs: each look while you talk and after a cancel, on a desktop and a phone, one picture per theme
import { createRequire } from 'node:module';
const { chromium } = createRequire('/tmp/wisp-qa-pw/')('playwright-core');
const here = new URL('.', import.meta.url), b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' });
const shot = async (v, s, theme, width, height) => {
  const p = await b.newPage({ viewport: { width, height }, deviceScaleFactor: 2 });
  p.on('pageerror', (e) => console.log(v, e.message));
  await p.goto(`${new URL('index.html', here)}?v=${v}&s=${s}&theme=${theme}`);
  const over = await p.evaluate(() => [...document.querySelectorAll('.bar,.over')].map((x) => x.scrollWidth - x.clientWidth).concat(document.documentElement.scrollWidth - innerWidth));
  if (over.some((x) => x > 0)) console.log(v, s, theme, width, 'over', over);
  const png = (await p.screenshot()).toString('base64'); await p.close(); return png;
};
await Promise.all(['a', 'b'].flatMap((v) => ['light', 'dark'].map(async (theme) => {
  const [live, gone, phone] = await Promise.all([shot(v, 'live', theme, 1100, 400), shot(v, 'dropped', theme, 1100, 400), shot(v, 'live', theme, 390, 820), shot(v, 'live', theme, 320, 568), shot(v, 'dropped', theme, 320, 568)]);
  const p = await b.newPage({ viewport: { width: 1560, height: 860 }, deviceScaleFactor: 1.5 });
  const i = (k, w) => `<img src="data:image/png;base64,${k}" style="width:${w}px;border-radius:14px;display:block">`;
  await p.setContent(`<body style="margin:0"><div style="display:flex;gap:20px;padding:16px;background:#8b8f94;width:max-content"><div style="display:grid;gap:20px">${i(live, 1100)}${i(gone, 1100)}</div>${i(phone, 390)}</div>`);
  await p.locator('body > div').screenshot({ path: new URL(`${v}-${theme}.png`, here).pathname }); await p.close();
})));
await b.close();
