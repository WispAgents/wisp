// node shots.mjs: both options, light and dark
import { createRequire } from 'node:module';
const { chromium } = createRequire('/tmp/wisp-qa-pw/')('playwright-core');
const here = new URL('.', import.meta.url), b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' });
for (const v of ['key', 'button']) for (const theme of ['light', 'dark']) {
  const p = await b.newPage({ viewport: { width: 1500, height: 400 }, deviceScaleFactor: 1.5 });
  await p.goto(`${new URL('index.html', here)}?v=${v}&theme=${theme}`);
  await p.locator('main').screenshot({ path: new URL(`${v}-${theme}.png`, here).pathname }); await p.close();
}
await b.close();
