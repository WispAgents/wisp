// node serve.mjs [port]: the real home page with a call section put in. /?o=a|b|c, &bare hides the switch between them.
import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path';
const here = import.meta.dirname, docs = path.resolve(here, '../../../docs'), read = (f) => fs.readFileSync(path.join(here, f), 'utf8');
const type = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.svg': 'image/svg+xml', '.avif': 'image/avif', '.webp': 'image/webp', '.png': 'image/png', '.json': 'application/json' };
const server = http.createServer((q, r) => {
  const u = new URL(q.url, 'http://x');
  if (u.pathname === '/') {
    const o = /^[abc]$/.test(u.searchParams.get('o') ?? '') ? u.searchParams.get('o') : 'a';
    const bar = u.searchParams.has('bare') ? '' : `<div id="mockbar">${[['a', 'A. Words'], ['b', 'B. App'], ['c', 'C. Crew']].map(([k, n]) => `<a class="${k === o ? 'on' : ''}" href="/?o=${k}#calls-h">${n}</a>`).join('')}</div>`;
    const page = fs.readFileSync(path.join(docs, 'index.html'), 'utf8').replace('<div class="solid">', () => `<div class="solid">${read('common.html')}${read(`${o}.html`).replace('<!--know-->', read('know.html'))}`).replace(/<script>\n\(function \(\) \{ var done = false[\s\S]*?<\/script>/, '').replace('</body>', () => `${bar}</body>`);
    r.writeHead(200, { 'content-type': type['.html'] }); return r.end(page);
  }
  const f = path.join(docs, path.normalize(decodeURIComponent(u.pathname)));
  if (!f.startsWith(docs + path.sep) || !fs.existsSync(f) || !fs.statSync(f).isFile()) { r.writeHead(404); return r.end(); }
  r.writeHead(200, { 'content-type': type[path.extname(f)] ?? 'application/octet-stream' }); fs.createReadStream(f).pipe(r);
});
server.listen(+(process.argv[2] ?? 0), '127.0.0.1', () => console.log(server.address().port));
