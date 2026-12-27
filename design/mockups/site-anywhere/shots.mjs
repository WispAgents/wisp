// node shots.mjs <port> <folder>: each section at 1440 and 390, light and dark
import { createRequire } from 'node:module';
const { chromium } = createRequire('/tmp/wisp-qa-pw/')('playwright-core'), [port, out] = process.argv.slice(2);
const b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' });
await Promise.all((process.argv[4] ?? 'a,b,c').split(',').flatMap((o) => [[o, 1440, 'light'], [o, 1440, 'dark'], [o, 820, 'dark'], [o, 390, 'light'], [o, 320, 'dark']]).map(async ([o, w, c]) => {
  const p = await b.newPage({ viewport: { width: w, height: 900 }, colorScheme: c, deviceScaleFactor: w < 500 ? 2 : 1.25, reducedMotion: 'reduce' }); p.on('pageerror', (e) => console.log(o, e.message));
  await p.goto(`http://127.0.0.1:${port}/?o=${o}&bare`); await p.locator('#anywhere').scrollIntoViewIfNeeded(); await p.waitForTimeout(600);
  const over = await p.evaluate(() => document.documentElement.scrollWidth - innerWidth); if (over > 0) console.log(o, w, 'over', over);
  const r = await p.locator('#anywhere').evaluate((e) => { const x = e.getBoundingClientRect(); return { y: x.top + scrollY - 64, h: x.height + 128 }; });
  await p.screenshot({ path: `${out}/${o}-${w}-${c}.jpg`, type: 'jpeg', quality: 82, fullPage: true, clip: { x: 0, y: r.y, width: w, height: r.h } }); }));
await b.close();
