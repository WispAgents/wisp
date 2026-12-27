// The home page's pictures of a call, of the real app on calls that are played to it (`pretend_says`, a debug build):
//   (cd apps/native && cargo build) && node design/mockups/site-calls/take.mjs <wisp-native> [talk,look,choose,switch]
// Needs playwright-core in /tmp/wisp-qa-pw, cwebp and ffmpeg. Writes docs/assets/app/native-call-*.
import { createRequire } from 'node:module'; import { execFile } from 'node:child_process'; import { promisify } from 'node:util';
import fs from 'node:fs'; import http from 'node:http'; import os from 'node:os'; import path from 'node:path';
const run = promisify(execFile), [bin, only] = process.argv.slice(2), root = path.resolve(import.meta.dirname, '../../..');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'site-calls-')), out = path.join(root, 'docs/assets/app');

// the shop the calls are about, as pictures: wide for before and after, 8:5 to choose from
const pots = ['#c8623f', '#e3b04b', '#5f7f73', '#39536b'].map((c) => `<svg viewBox="0 0 100 110"><path d="M34 8h32l-4 18c22 10 30 30 26 50-3 18-18 26-38 26S15 94 12 76c-4-20 4-40 26-50z" fill="${c}"/><path d="M34 8h32l-2 7H36z" fill="#0003"/></svg>`);
const css = '*{box-sizing:border-box;margin:0}body{font:17px/1.45 -apple-system,system-ui;color:#241d18;height:100vh;overflow:hidden}header{display:flex;gap:28px;padding:22px 44px;align-items:center}header b{margin-right:auto;font-size:20px}h1{letter-spacing:-.035em;line-height:1.02}.btn{display:inline-block;background:#241d18;color:#fff;border-radius:99px;padding:13px 26px;font-weight:600}.f{border:1px solid #cfc7bf;border-radius:9px;padding:12px 14px;margin-top:12px;color:#7c7068;background:#fff}svg{display:block}';
const head = (l) => `<header><b>Clay Street</b>${l.map((x) => `<span>${x}</span>`).join('')}</header>`;
const nav = head(['Shop', 'Studio', 'Basket']), small = head(['Basket']);
const pages = (phone) => ({
  before: `<body style="background:#fff">${phone ? small : nav}<div style="padding:${phone ? '10px 44px' : '16px 44px'}"><h1 style="font-size:34px;font-weight:600;letter-spacing:0">Our products</h1><div style="display:grid;grid-template-columns:repeat(${phone ? 2 : 4},1fr);gap:20px;margin-top:22px">${pots.map((p, i) => `<div style="border:1px solid #ddd;padding:18px"><div style="width:${phone ? 110 : 120}px;margin:0 auto;filter:grayscale(.75)">${p}</div><p style="margin-top:12px">Vase ${i + 1}<br><span style="color:#888">€${[48, 36, 52, 40][i]}.00</span></p></div>`).join('')}</div></div>`,
  // what counts is in its right half: the handle stands in the middle
  after: `<body style="background:#f3dcc6">${phone ? small : nav}<div style="position:absolute;left:44px;bottom:${phone ? 90 : 60}px;width:${phone ? 210 : 330}px">${pots[0]}</div><div style="position:absolute;left:calc(50% + ${phone ? 26 : 48}px);right:${phone ? 24 : 44}px;top:${phone ? 100 : 92}px"><h1 style="font-size:${phone ? 47 : 64}px;font-weight:750">Made on a wheel, not a line.</h1>${phone ? '' : '<p style="margin-top:16px;font-size:20px">Four new vases. Forty of each.</p>'}<span class="btn" style="margin-top:22px">See the vases</span></div><div style="position:absolute;left:calc(50% + ${phone ? 46 : 48}px);bottom:${phone ? 90 : 60}px;display:flex;align-items:flex-end;gap:18px">${pots.slice(1).map((p, i) => `<div style="width:${(phone ? [84, 62, 74] : [124, 94, 110])[i]}px">${p}</div>`).join('')}</div>`,
  one: `<body style="background:#fbf6f0">${small}<div style="zoom:1.4;max-width:430px;margin:0 auto"><h1 style="font-size:40px">Checkout</h1><div class="f">Email</div><div class="f">Address</div><div class="f">Card number</div><div class="btn" style="margin-top:18px;display:block;text-align:center">Pay €84</div></div>`,
  steps: `<body style="background:#fbf6f0">${small}<div style="zoom:1.4;max-width:600px;margin:10px auto"><p style="display:flex;gap:34px;font-weight:600"><span>1 Email</span><span style="color:#b9aca1">2 Delivery</span><span style="color:#b9aca1">3 Pay</span></p><div style="height:5px;border-radius:9px;margin:14px 0 40px;background:linear-gradient(90deg,#c8623f 33%,#e6dace 33%)"></div><h1 style="font-size:46px">Where do we send the receipt?</h1><div class="f" style="font-size:20px;margin-top:26px">Email</div><div class="btn" style="margin-top:18px">Next</div></div>`,
  side: `<body style="display:grid;grid-template-columns:1fr 1fr;background:#fbf6f0"><div style="zoom:1.4;padding:40px 30px"><h1 style="font-size:38px">Checkout</h1><div class="f">Email</div><div class="f">Address</div><div class="f">Card number</div><div class="btn" style="margin-top:18px">Pay €84</div></div><div style="zoom:1.4;background:#f3dcc6;padding:40px 30px"><div style="width:170px">${pots[0]}</div><p style="margin-top:22px;display:flex;justify-content:space-between"><span>Tall vase</span><b>€48</b></p><p style="display:flex;justify-content:space-between"><span>Small vase</span><b>€36</b></p></div>`,
});
const sizes = { before: [1216, 560], after: [1216, 560], one: [1040, 650], steps: [1040, 650], side: [1040, 650] };
const b = await createRequire('/tmp/wisp-qa-pw/')('playwright-core').chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' });
await Promise.all([false, true].flatMap((phone) => Object.entries(pages(phone)).map(async ([k, h]) => {
  const [width, height] = phone && k.length > 4 && k !== 'steps' ? [620, 700] : sizes[k], p = await b.newPage({ viewport: { width, height }, deviceScaleFactor: 2 });
  await p.setContent(`<!doctype html><meta charset="utf8"><style>${css}</style>${h}`); await p.screenshot({ path: `${tmp}/${phone ? 'p-' : 'd-'}${k}.png` }); await p.close();
}))); await b.close();
const web = http.createServer((q, r) => { const f = path.join(tmp, path.basename(q.url)); if (!f.endsWith('.png') || !fs.existsSync(f)) { r.writeHead(404); return r.end(); } r.writeHead(200, { 'content-type': 'image/png' }); fs.createReadStream(f).pipe(r); });
await new Promise((ok) => { web.listen(0, '127.0.0.1', ok); });

const pic = (phone, k) => ({ path: `http://127.0.0.1:${web.address().port}/${phone ? 'p' : 'd'}-${k}.png`, size: phone && k.length > 4 && k !== 'steps' ? [620, 700] : sizes[k] });
const say = (you, it, more = []) => [{ type: 'ready', rate: 24000 }, { type: 'words', text: you, sent: true }, { type: 'state', state: 'speaking' }, { type: 'say', n: 1, text: it }, ...more];
const call = (id, title, says, loud) => ({ id, title, project: 'shop', says, ...(loud ? { loud } : {}) });
const help = (...l) => ({ type: 'helpers', helpers: l.map(([name, state, ask], i) => ({ id: `h${i}`, name, state, ...(ask ? { ask } : {}) })) });
const views = {
  talk: () => [call('c', 'Checkout fails on Safari', say('Checkout fails on Safari. Can we fix it today?', 'Two agents are on it. One is reproducing it in Safari, the other is reading last night’s change.', [help(['Reproduce it in Safari', 'working'], ['Read last night’s change', 'working'])]), 0.3)],
  look: (ph) => [call('c', 'New shop page', say('Show me what changed.', ph ? 'Here’s the new shop page.' : 'Here’s the new shop page. Drag across to compare.', [{ type: 'screen', blocks: [{ type: 'compare', title: 'The shop page', before: pic(ph, 'before'), after: pic(ph, 'after') }] }]), 0.3)],
  choose: (ph) => [call('c', 'Shorter checkout', say('How could checkout be shorter?', 'Three ways to do it. Which one do you want?', [{ type: 'screen', blocks: [{ type: 'question', question: 'Which checkout?', options: [['One page', 'Everything at once', 'one'], ['Three steps', 'One question at a time', 'steps'], ['Side by side', 'What you buy stays in view', 'side']].map(([label, note, k]) => ({ label, note, ...pic(ph, k) })) }] }]), 0.3)],
  switch: () => [
    call('a', 'Checkout fails on Safari', [{ type: 'ready', rate: 24000 }, help(['Fix the Safari cookie', 'needs', { id: 'q', question: 'Change the cookie for every browser?', options: ['Every browser', 'Safari only'] }])]),
    call('b', 'New shop page', [{ type: 'ready', rate: 24000 }, help(['Write the page’s tests', 'working'])]),
    call('c', 'Release 2.4', say('Can we ship today?', 'All 212 tests pass. The release notes are the last thing left.', [help(['Write the release notes', 'working'])]), 0.3)],
};
const clean = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith('WISP_')));
async function take(view, phone, theme) {
  const name = `native-call-${view}${phone ? '-pocket' : ''}-${theme}`, home = path.join(tmp, name), png = path.join(tmp, `${name}.png`), asks = `${home}.ask`; fs.mkdirSync(home);
  fs.writeFileSync(asks, `call ${JSON.stringify(views[view](phone))}`);
  await run(bin, ['--realtime', '--size', phone ? '390x640' : '1280x800', '--scale', '2', '--theme', theme, '--at', '5', '--snap', png], { timeout: 50000, env: { ...clean, WISP_NATIVE_HOME: home, WISP_URL: 'http://127.0.0.1:1', WISP_NATIVE_QA_ASKS: asks, WISP_NATIVE_QA_HIDDEN: '1', WISP_NATIVE_MENUS: '1', ...(phone ? { WISP_NATIVE_POCKET: '1' } : {}) } });
  await Promise.all((phone ? [390, 780] : [640, 960, 1440, 2160]).flatMap((w) => [
    run('cwebp', ['-quiet', '-q', '84', '-resize', String(w), '0', png, '-o', `${out}/${name}-${w}.webp`]),
    run('ffmpeg', ['-v', 'error', '-y', '-i', png, '-vf', `scale=${w}:-2:flags=lanczos`, '-frames:v', '1', '-c:v', 'libsvtav1', '-crf', '30', '-pix_fmt', 'yuv420p10le', `${out}/${name}-${w}.avif`])]));
  console.log(name);
}
const jobs = Object.keys(views).filter((v) => !only || only.split(',').includes(v)).flatMap((v) => [false, true].flatMap((p) => ['light', 'dark'].map((t) => [v, p, t])));
for (let i = 0; i < jobs.length; i += 4) await Promise.all(jobs.slice(i, i + 4).map((j) => take(...j).catch((e) => { console.log(j.join(' '), 'FAILED', e.message.slice(0, 400)); process.exitCode = 1; })));
web.close(); console.log(tmp);
