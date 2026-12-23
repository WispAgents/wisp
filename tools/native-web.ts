#!/usr/bin/env node
// The app for a browser (ADR-0229): builds apps/native for the web with the pinned Rune's own script, then puts it in the
// web bundle as `assets/native-<hash>/` with its page, `app.html`. `wisp serve` sends that page to a browser that can run
// it and today's to the rest, so a bundle without this step is the one it always was.
//
//   node tools/native-web.ts [--dist=apps/web/dist] [--dev] [--from=<a folder already built>] [--json]

import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { brotliCompressSync, constants } from 'node:zlib';
import { fileURLToPath } from 'node:url';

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
const dist = resolve(ROOT, flag('dist') ?? 'apps/web/dist');
let built = flag('from');
if (built === undefined) {
  built = join(process.env['CARGO_TARGET_DIR'] ?? join(NATIVE, 'target'), dev ? 'web-dev-site' : 'web-site');
  const r = spawnSync('bash', [join(rune(), 'scripts/web-build.sh'), 'wisp-native', dev ? '--dev' : '--size', '--out', built], { cwd: NATIVE, stdio: ['ignore', process.stderr.fd, 'inherit'] });
  if (r.status !== 0) process.exit(r.status ?? 1);
}
const from = resolve(built);
if (!existsSync(join(dist, 'index.html'))) throw new Error(`no page in ${dist}: npm run build first`);

const SKIP = /(^\.)|(\.d\.ts$)|(^index\.html$)/;
const mine = files(from).filter((f) => !SKIP.test(f));
const hash = createHash('sha256');
for (const f of mine) hash.update(f).update('\0').update(readFileSync(join(from, f)));
const name = `native-${hash.digest('hex').slice(0, 16)}`;

const assets = join(dist, 'assets');
mkdirSync(assets, { recursive: true });
for (const old of readdirSync(assets).filter((d) => /^native-[0-9a-f]+$/.test(d) && d !== name)) rmSync(join(assets, old), { recursive: true });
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
writeFileSync(join(dist, 'app.html'), readFileSync(join(NATIVE, 'web/app.html'), 'utf8').replaceAll('APP/', `/assets/${name}/`));

const mb = (n: number): string => `${(n / 1e6).toFixed(2)} MB`;
if (flag('json') !== undefined) console.log(JSON.stringify({ name, program: program.length, brotli: packed.length, js: statSync(join(out, 'app.js')).size }));
else console.log(`${name}: ${mb(program.length)}, ${mb(packed.length)} to download`);
