// node shots.mjs <port> <folder> [a0,b3]: each section at 1440 and 390, light and dark
import { createRequire } from 'node:module';
const { chromium } = createRequire('/tmp/wisp-qa-pw/')('playwright-core'), [port, out, only] = process.argv.slice(2);
const b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' });
const one = async (o, t, w, c) => { const p = await b.newPage({ viewport: { width: w, height: 900 }, colorScheme: c, deviceScaleFactor: w < 500 ? 2 : 1.25, reducedMotion: 'reduce' }); p.on('pageerror', (e) => console.log(o, e.message));
  await p.goto(`http://127.0.0.1:${port}/?o=${o}&t=${t}&bare`); const s = p.locator(`.cl-${o}`); await s.scrollIntoViewIfNeeded(); await p.waitForTimeout(500);
  const over = await p.evaluate(() => document.documentElement.scrollWidth - innerWidth); if (over > 0) console.log(o, w, 'over', over);
  const r = await s.evaluate((e) => { const x = e.getBoundingClientRect(); return { y: x.top + scrollY - 64, h: x.height + 128 }; });
  await p.screenshot({ path: `${out}/${o}${t}-${w}-${c}.jpg`, type: 'jpeg', quality: 82, fullPage: true, clip: { x: 0, y: r.y, width: w, height: r.h } }); await p.close(); };
const jobs = []; for (const [o, t] of [['a', 0], ['b', 0], ['b', 1], ['b', 2], ['b', 3], ['c', 1]]) for (const w of [1440, 390]) for (const c of ['light', 'dark']) if (o !== 'b' || t === 0 || (w === 1440) === (c === 'light')) if (!only || only.split(',').includes(o + t)) jobs.push([o, t, w, c]);
for (let i = 0; i < jobs.length; i += 6) await Promise.all(jobs.slice(i, i + 6).map((j) => one(...j)));
// once with motion on: no errors, and the last word gets said
await Promise.all(['a', 'b', 'c'].map(async (o) => { const p = await b.newPage({ viewport: { width: 1440, height: 900 } }); p.on('pageerror', (e) => console.log(o, e.message)); await p.goto(`http://127.0.0.1:${port}/?o=${o}&bare`); await p.waitForTimeout(2600); console.log(o, 'words left', await p.evaluate((o) => document.querySelectorAll(`.cl-${o} .on .cl-w:not(.on)`).length, o)); await p.close(); }));
await b.close();
