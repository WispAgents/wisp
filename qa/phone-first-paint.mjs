// The phone app's start, measured as a phone would feel it: the production bundle (mobile/web/vite.perf.config.ts: the
// shipped bundle with the dev stand-ins, served by `vite preview`) in a 412×915 page at a throttled CPU, opened twice
// per fresh profile (the second open has the last run's rows in IndexedDB, as an app relaunch does). Prints first paint, the first screen
// (`wisp:first-screen`), layout shift and long tasks, median over the runs, for each URL given.
//
//   node qa/phone-first-paint.mjs http://127.0.0.1:5193/?platform=android http://127.0.0.1:5192/?platform=android
//   RUNS=9 CPU=6 LATENCY=8 node qa/phone-first-paint.mjs <url>…   (two URLs: a before and an after build, interleaved)
import { launchBrowser } from './lib.mjs';

const urls = process.argv.slice(2);
if (urls.length === 0) {
  console.error('usage: node qa/phone-first-paint.mjs <url>…');
  process.exit(2);
}
const RUNS = Number(process.env.RUNS ?? 9);
const CPU = Number(process.env.CPU ?? 6);
// each request's own wait, as a WebView's asset handler adds one per file (Capacitor's shouldInterceptRequest): 0 = none
const LATENCY = Number(process.env.LATENCY ?? 0);

const OBSERVE = () => {
  const w = window;
  w.__shift = 0;
  w.__shifts = [];
  w.__long = [];
  new PerformanceObserver((l) => {
    for (const e of l.getEntries()) {
      if (e.hadRecentInput) continue;
      w.__shift += e.value;
      if (e.value > 0) w.__shifts.push({ t: Math.round(e.startTime), v: e.value, nodes: (e.sources ?? []).map((s) => s.node?.getAttribute?.('data-part') || s.node?.getAttribute?.('data-kit') || s.node?.nodeName) });
    }
  }).observe({ type: 'layout-shift', buffered: true });
  new PerformanceObserver((l) => {
    for (const e of l.getEntries()) w.__long.push(Math.round(e.duration));
  }).observe({ type: 'longtask', buffered: true });
};

async function once(browser, url) {
  const ctx = await browser.newContext({ viewport: { width: 412, height: 915 }, deviceScaleFactor: 2.6, isMobile: true, hasTouch: true });
  const page = await ctx.newPage();
  const cdp = await ctx.newCDPSession(page);
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: CPU });
  if (LATENCY > 0) await cdp.send('Network.emulateNetworkConditions', { offline: false, latency: LATENCY, downloadThroughput: -1, uploadThroughput: -1 });
  await page.addInitScript(OBSERVE);
  const out = [];
  for (const open of ['first', 'again']) {
    await page.goto(url, { waitUntil: 'load' });
    await page.waitForFunction(() => performance.getEntriesByName('wisp:first-screen').length > 0, null, { timeout: 30_000 });
    await page.waitForTimeout(1500); // what moves just after the first screen counts too
    out.push(
      await page.evaluate((open) => ({
        open,
        fcp: performance.getEntriesByName('first-contentful-paint')[0]?.startTime ?? NaN,
        screen: performance.getEntriesByName('wisp:first-screen')[0]?.startTime ?? NaN,
        cls: window.__shift,
        shifts: window.__shifts,
        long: window.__long.reduce((a, b) => a + b, 0),
        requests: performance.getEntriesByType('resource').filter((r) => r.startTime < (performance.getEntriesByName('wisp:first-screen')[0]?.startTime ?? 0)).length,
      }), open),
    );
  }
  await ctx.close();
  return out;
}

const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.floor(s.length / 2)];
};

const browser = await launchBrowser();
const results = new Map(urls.map((u) => [u, []]));
for (let i = 0; i < RUNS; i++) for (const u of urls) results.get(u).push(...(await once(browser, u))); // interleaved: drift hits both alike
await browser.close();

for (const [u, rs] of results) {
  console.log(`\n${u}  (CPU ×${CPU}, ${LATENCY} ms a request, ${RUNS} runs)`);
  for (const open of ['first', 'again']) {
    const r = rs.filter((x) => x.open === open);
    console.log(
      `  ${open.padEnd(6)} first paint ${median(r.map((x) => x.fcp)).toFixed(0)} ms · first screen ${median(r.map((x) => x.screen)).toFixed(0)} ms · CLS ${Math.max(...r.map((x) => x.cls)).toFixed(4)} (worst) · long tasks ${median(r.map((x) => x.long))} ms · requests before it ${median(r.map((x) => x.requests))}`,
    );
  }
  const shifted = rs.flatMap((x) => x.shifts);
  if (shifted.length) console.log('  shifts:', JSON.stringify(shifted.slice(0, 6)));
}
