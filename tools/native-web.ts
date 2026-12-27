#!/usr/bin/env node
// What `wisp serve` sends a browser (ADR-0229, ADR-0266), written to apps/native/web/dist: the app, built for the web with the
// pinned Rune's own script, as `assets/native-<hash>/` with its page `app.html`; its service worker, icons and manifest;
// and `index.html`, for a browser that can't run the app.
//
//   node tools/native-web.ts [--dist=apps/native/web/dist] [--dev] [--page] [--from=<a folder already built>] [--json]
//
// --page: all but the app, in a second and without its toolchain, for what only needs wisp to have a page.

import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { brotliCompressSync, constants } from 'node:zlib';
import { fileURLToPath } from 'node:url';
import { buildSync } from 'esbuild';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const NATIVE = join(ROOT, 'apps/native');
const flag = (name: string): string | undefined => {
  const hit = process.argv.slice(2).find((a) => a === `--${name}` || a.startsWith(`--${name}=`));
  return hit === undefined ? undefined : hit.includes('=') ? hit.slice(hit.indexOf('=') + 1) : '';
};

/** Rune's own checkout: cargo knows where the pinned one is. */
function rune(): string {
  const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version=1', '--locked'], { cwd: NATIVE, maxBuffer: 1 << 28, encoding: 'utf8' })) as {
    packages: { name: string; manifest_path: string }[];
  };
  const at = meta.packages.find((p) => p.name === 'rune')?.manifest_path;
  if (!at) throw new Error('cargo metadata names no rune');
  return resolve(dirname(at), '../..');
}

/** Every file under a folder, sorted, as paths from it. */
function files(dir: string, under = ''): string[] {
  return readdirSync(join(dir, under), { withFileTypes: true })
    .flatMap((e) => (e.isDirectory() ? files(dir, join(under, e.name)) : [join(under, e.name)]))
    .sort();
}

const dev = flag('dev') !== undefined;
const dist = resolve(ROOT, flag('dist') ?? 'apps/native/web/dist');
rmSync(dist, { recursive: true, force: true });
cpSync(join(NATIVE, 'web/public'), dist, { recursive: true });
cpSync(join(NATIVE, 'web/index.html'), join(dist, 'index.html'));
buildSync({ entryPoints: [join(NATIVE, 'web/sw.ts')], outfile: join(dist, 'sw.js'), bundle: true, format: 'iife', target: 'es2022', minify: !dev, logLevel: 'warning' });
if (flag('page') !== undefined) process.exit(0);

let built = flag('from');
if (built === undefined) {
  built = join(process.env['CARGO_TARGET_DIR'] ?? join(NATIVE, 'target'), dev ? 'web-dev-site' : 'web-site');
  const r = spawnSync('bash', [join(rune(), 'scripts/web-build.sh'), 'wisp-native', dev ? '--dev' : '--size', '--out', built], { cwd: NATIVE, stdio: ['ignore', process.stderr.fd, 'inherit'] });
  if (r.status !== 0) process.exit(r.status ?? 1);
}
const from = resolve(built);

const SKIP = /(^\.)|(\.d\.ts$)|(^index\.html$)/;
const mine = files(from).filter((f) => !SKIP.test(f));
const hash = createHash('sha256');
for (const f of mine) hash.update(f).update('\0').update(readFileSync(join(from, f)));
const name = `native-${hash.digest('hex').slice(0, 16)}`;

const assets = join(dist, 'assets');
mkdirSync(assets, { recursive: true });
const out = join(assets, name);
for (const f of mine) {
  mkdirSync(dirname(join(out, f)), { recursive: true });
  cpSync(join(from, f), join(out, f));
}
// too big for the server to compress as it runs: once, here, and only so
const program = readFileSync(join(out, 'app_bg.wasm'));
const packed = brotliCompressSync(program, {
  params: {
    [constants.BROTLI_PARAM_QUALITY]: dev ? 1 : 11,
    [constants.BROTLI_PARAM_LGWIN]: 24,
    [constants.BROTLI_PARAM_SIZE_HINT]: program.length,
  },
});
writeFileSync(join(out, 'app_bg.wasm.br'), packed);
rmSync(join(out, 'app_bg.wasm')); // the server unpacks it for whoever can't (statics/mod.rs): no need to install both
const { side_assets: beside } = JSON.parse(readFileSync(join(from, 'assets.json'), 'utf8')) as { side_assets: Record<string, string> };
const at = Object.fromEntries(Object.entries(beside).map(([k, f]) => [k, `/assets/${name}/${f}`]));
const page = readFileSync(join(NATIVE, 'web/app.html'), 'utf8').replaceAll('APP/', `/assets/${name}/`).replace('APP_FILES', () => JSON.stringify(at));
writeFileSync(join(dist, 'app.html'), page);

const mb = (n: number): string => `${(n / 1e6).toFixed(2)} MB`;
if (flag('json') !== undefined) console.log(JSON.stringify({ name, program: program.length, brotli: packed.length, js: statSync(join(out, 'app.js')).size }));
else console.log(`${name}: ${mb(program.length)}, ${mb(packed.length)} to download`);
