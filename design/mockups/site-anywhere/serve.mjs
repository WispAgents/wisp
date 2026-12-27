// node serve.mjs [port]: the real home page with a 'run anywhere' section put last (docs folder: second argument). /?o=a|b|c, &bare hides the switch between them.
import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path';
import { BOXES } from './boxes.mjs';
import { CREW, spiritSvg } from '../../../docs/assets/field/spirits.js';
const here = import.meta.dirname, docs = path.resolve(process.argv[3] ?? path.join(here, '../../../docs')), read = (f) => fs.readFileSync(path.join(here, f), 'utf8');
const type = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.svg': 'image/svg+xml', '.avif': 'image/avif', '.webp': 'image/webp', '.png': 'image/png', '.json': 'application/json' };
// a drawing's gradients are found by id: its own ids, or one hidden twin in the hero blanks it
const own = (svg) => [...svg.matchAll(/ id="([^"]+)"/g)].reduce((s, [, id]) => s.replaceAll(`id="${id}"`, `id="any-${id}"`).replaceAll(`#${id})`, `#any-${id})`), svg);
const fill = (h) => h.replace(/<!--spirit:(\w+)-->/g, (_, n) => own(spiritSvg(CREW.find((c) => c.name === n).code)).replace('<svg', '<svg aria-hidden="true"'));
http.createServer((q, r) => {
  const u = new URL(q.url, 'http://x');
  if (u.pathname === '/') {
    const o = /^[a-f]$/.test(u.searchParams.get('o') ?? '') ? u.searchParams.get('o') : 'd';
    const bar = u.searchParams.has('bare') ? '' : `<div id="mockbar">${[['d', '1. Sandboxes'], ['e', '2. Windows'], ['f', '3. Computers']].map(([k, n]) => `<a class="${k === o ? 'on' : ''}" href="/?o=${k}#anywhere">${n}</a>`).join('')}</div>`;
    const page = fs.readFileSync(path.join(docs, 'index.html'), 'utf8'), end = page.indexOf('</section>', page.indexOf('<section id="hub"')) + 10;
    r.writeHead(200, { 'content-type': type['.html'] });
    return r.end((page.slice(0, end) + (BOXES[o] ? fill(read('b2.html')).replace('<!--boxes-->', () => BOXES[o]) : fill(read(`${o}.html`))) + page.slice(end)).replace('</head>', () => `${read('common.html')}</head>`).replace('</body>', () => `${bar}</body>`));
  }
  const f = path.resolve(docs, `.${decodeURIComponent(u.pathname)}`);
  if (!f.startsWith(docs + path.sep) || !fs.existsSync(f) || !fs.statSync(f).isFile()) { r.writeHead(404); return r.end(); }
  r.writeHead(200, { 'content-type': type[path.extname(f)] ?? 'application/octet-stream' }); fs.createReadStream(f).pipe(r);
}).listen(Number(process.argv[2] ?? 0), '127.0.0.1', function () { console.log(this.address().port); });
