// Mocks for Sign in with Apple on the grid's sign-in page (ADR-0172). base.html is the real page, rendered by
// apps/grid/src/pages/signin.rs with GitHub and Google; each mock adds Apple its own way.
//   node docs/ux/2026-12-05-apple-signin/build.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = path.dirname(fileURLToPath(import.meta.url));
const base = fs.readFileSync(path.join(dir, 'base.html'), 'utf8').replace('<head>', '<head><base href="https://grid.trywisp.dev/">');

const APPLE = `<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M16.37 12.73c-.02-2.3 1.88-3.4 1.96-3.46-1.07-1.56-2.73-1.78-3.32-1.8-1.41-.14-2.76.83-3.47.83-.72 0-1.82-.81-3-.79-1.54.02-2.96.9-3.76 2.27-1.6 2.78-.41 6.9 1.15 9.16.76 1.1 1.67 2.34 2.86 2.3 1.15-.05 1.58-.74 2.97-.74 1.38 0 1.77.74 2.98.72 1.23-.02 2.01-1.12 2.76-2.23.87-1.28 1.23-2.52 1.25-2.58-.03-.01-2.4-.92-2.38-3.68ZM14.1 5.98c.63-.77 1.06-1.83.94-2.89-.91.04-2.01.61-2.66 1.37-.58.67-1.1 1.76-.96 2.8 1.01.08 2.05-.52 2.68-1.28Z"/></svg>`;
const appleBtn = (cls = 'btn') => `<a class="${cls}" href="/auth/apple/start">${APPLE}<span><span class="cw">Continue with </span>Apple</span></a>`;
const ways = /<div class="ways">([\s\S]*?)<\/div>\s*<div class="fine">/;
const [github, google] = base.match(ways)[1].split(/(?=<a class="btn)/);
const plain = (s) => s.replace('class="btn first"', 'class="btn"');
const first = (s) => s.replace('class="btn"', 'class="btn first"');

const mocks = {
  // A: a third button like the others, after Google.
  a: `${github}${google}${appleBtn()}`,
  // B: the same button, first on an iPhone, iPad or Mac (the page reads the User-Agent); GitHub first elsewhere.
  b: `${first(appleBtn())}${plain(github)}${google}`,
  // C: Apple's own black button (HIG), full width under the two.
  c: `${github}${google}</div><div class="ways" style="margin-top:10px">${appleBtn('btn apple-black')}`,
};
const css = `<style>.apple-black{background:#000!important;color:#fff!important;border-color:#000!important;width:100%;justify-content:center}
[data-theme=dark] .apple-black,@media (prefers-color-scheme:dark){.apple-black{background:#fff!important;color:#000!important}}</style>`;
for (const [k, inner] of Object.entries(mocks)) {
  const html = base.replace(ways, `<div class="ways">${inner}</div>\n    <div class="fine">`).replace('</head>', `${css}</head>`);
  fs.writeFileSync(path.join(dir, `mock-${k}.html`), html);
}
console.log('mock-a.html mock-b.html mock-c.html');
