// Budgets fail CI (ADR-0011, plan §8). The UI half, measured on the build (`npm run build --workspace
// @wisp/web` first): what the first screen loads, brotli-compressed at the quality the edge serves
// (crates/wisp-api statics: brotli 11):
//   first screen JS / CSS   every file each look's first screen fetches   ≤ its ratchet (FIRST_SCREEN_BUDGETS), the goal 120 / 30 KB br
//   initial JS / CSS        index.html's own files                         ≤ 120 / 30 KB br
// "The first screen" (ADR-0105): the built app opened cold in headless Chrome, at a desktop width and as the phone app,
// up to the shell's `wisp:first-screen` mark (drawn, the home list here, painted): tools/first-screen.ts. The tags
// index.html names (the entry and its preloads) missed every lazy chunk the first screen asks for (perf audit r1 #1:
// 118 KB counted, 309 KB loaded): they stay gated at 120 / 30, and each look's first screen is gated at its own
// ratchet, FIRST_SCREEN_BUDGETS (ADR-0105 §4), which only goes down toward 120 / 30. Lazy chunks that load after the
// mark (a task's view, the palette, the plugins' later parts) are listed and each held under a ceiling of its own
// (LAZY_CHUNK_BUDGETS, else LAZY_CHUNK_MAX_BR; ADR-0118), and mermaid's never loads with the first screen. CI
// (.github/workflows/suite.yml) runs this after the web build and fails on a miss; under GitHub Actions the numbers
// also go to the job summary ($GITHUB_STEP_SUMMARY). `--entry-only` counts index.html's tags alone (no browser: the
// tool's own tests). The server half is measured by the Rust spikes and gated there: `SERVER_BUDGETS` by
// spikes/server-budgets (a CI step, ADR-0080, ADR-0082: cold start, idle RSS, the list, patch latency, append rate,
// write amplification), `EVENT_BUDGETS` by spikes/events (not a CI step; its append rate is the function
// spikes/server-budgets gates).
//
//   node tools/budgets.ts [--dist=apps/web/dist] [--json] [--summary=<file>] [--entry-only]

import { brotliCompressSync, constants } from 'node:zlib';
import { appendFileSync, readFileSync, readdirSync, existsSync } from 'node:fs';
import { join, relative } from 'node:path';
import { firstScreen, FIRST_SCREEN_DEADLINE_MS, LOOKS, type Look, type Loaded } from './first-screen.ts';

/** ADR-0011's initial budgets: the goal for each look's first screen, and the gate on index.html's own files.
 *  CSS: ADR-0207, 30.5 until its named cut lands (then back to 30). */
export const BUDGETS = { initialJsBr: 120 * 1024, initialCssBr: 30.5 * 1024 } as const;

export interface LookBudget {
  readonly jsBr: number;
  readonly cssBr: number;
}

/** Each look's first screen, gated (ADR-0105 §4): a ratchet set at the honest numbers plus 2 KB on 2026-11-19
 * (desktop JS 171.1, phone JS 164.9, desktop CSS 28.6, phone CSS 39.5 KB br). It only goes down: a cut that lands
 * lowers it to the new number plus 2 KB, toward BUDGETS; raising it needs a new ADR. */
export const FIRST_SCREEN_BUDGETS: Readonly<Record<Look, LookBudget>> = {
  // ADR-0185 §2: the row menu off the first screen (desktop JS 171.7, phone JS 161.6 KB br on 2026-12-07)
  // ADR-0194: 174 until the grip drag and the @ / menu leave the first screen (then back to 173)
  // ADR-0207: 175.5 / 165.5 JS and 30.5 / 41.5 CSS until ADR-0194's cut and the Watch and fallback-feed CSS leave
  // the first screen (then back to 174 / 164 and 30 / 41)
  // ADR-0213: JS 176.5 / 166.5 for Undock until ADR-0207's cut and the task window's own lazy frame land (then back
  // to 175.5 / 165.5, and on to ADR-0207's numbers)
  // ADR-0216: ADR-0207's cut landed (desktop JS 175.3, phone 166.2 KB br on 2026-12-13); back to 175.5 / 165.5 once
  // the task window's frame is its own lazy entry
  // ADR-0222: chunk hashes are blanked before brotli (hashMask), which measures JS 3.9 KB lower with the same code
  // (desktop 179.8 → 175.9, phone 170.4 → 166.5 KB br on 2026-12-20): the JS ratchets go down by 3.8 KB, the same slack.
  // ADR-0213's next numbers are 3.8 KB lower with them (171.7 / 161.7); CSS has no hashed names and doesn't move
  desktop: { jsBr: Math.round(172.7 * 1024), cssBr: 30.5 * 1024 },
  phone: { jsBr: 163 * 1024, cssBr: 41.5 * 1024 }, // JS: ADR-0225; CSS: ADR-0138, ADR-0207
};

/** A lazy chunk with its own ceiling: `pattern` names its file in assets/; `neverFirst` fails the build when any look's
 *  first screen (or index.html) loads it. */
export interface LazyChunkBudget {
  readonly name: string;
  readonly pattern: RegExp;
  readonly brMax: number;
  readonly neverFirst?: boolean;
}

/** Lazy chunks with a ceiling of their own (ADR-0118). mermaid's core is 133.9 KB br at 12.3.0 (2026-11-25): it loads
 *  on the first diagram only, never with the first screen; its diagram types are chunks of their own, under the
 *  general ceiling. */
// ADR-0222: 140 → 139.5 KB with hashes blanked (136.7 KB br measured, was 137.1)
export const LAZY_CHUNK_BUDGETS: readonly LazyChunkBudget[] = [{ name: 'mermaid', pattern: /^assets\/mermaid\.core-[\w-]+\.js$/, brMax: 139.5 * 1024, neverFirst: true }];

/** Any other lazy chunk, each on its own: the largest was mermaid's elk layout at 347.2 KB br (2026-11-25). */
export const LAZY_CHUNK_MAX_BR = 360 * 1024;

/** `wisp serve`'s budgets (plan §8) on a home of 5 000 tasks, measured and gated in PR CI by `spikes/server-budgets` (it
 * exits 1 on a miss; its constants must equal these: tools/test/budgets.test.ts). */
export const SERVER_BUDGETS = {
  /** process start → the first successful HTTP response: the median of 5 rounds, each the median of 5 restarts (ADR-0089) */
  coldStartMs: 150,
  /** the server's resident set once settled, after a client read the list */
  idleRssMb: 120,
  /** the UI's first read (`GET /api/events?fresh=list` → the list snapshot's first page, ADR-0081), the median of 5
   * rounds of 12 reads (ADR-0089) */
  listMs: 5,
  /** a running task's output written → each client's patch carrying it, p99; 10 tasks streaming, 4 clients (ADR-0082);
   * the median of 3 rounds' p99 (ADR-0089) */
  patchP99Ms: 150,
  /** durable events a second into the event log, 1 000 a transaction (spikes/events' `append_rate`) */
  appendPerS: 20_000,
  /** bytes the store wrote (WAL + database growth) ÷ the activity the 10 streaming tasks kept, at real agents' step
   * sizes and rates (ADR-0085: a ratchet, lowered by each cut that lands; ADR-0088: 48 → 44, other plugins' per-turn
   * commits cut, 35.9–39.4 measured on macOS; Linux reads ~1.5 above) */
  writeAmplification: 44,
} as const;

/** The durable event log's budgets (ADR-0044), measured and gated by `spikes/events` (it exits 1 on a miss). */
export const EVENT_BUDGETS = {
  /** emit → in-process handler, p99 */
  emitToHandlerP99Ms: 1,
  /** durable appends a second: the server's budget, gated in PR CI by spikes/server-budgets */
  durableAppendPerS: SERVER_BUDGETS.appendPerS,
  /** replay of 100 000 events to a durable subscription */
  replay100kMs: 1_000,
  /** the events:* topic to a client, p99 (the sync path's budget: spikes/sync-bench-rs) */
  topicP99Ms: 150,
  /** write amplification of a bulk append (one session streaming 2 MB in 5 000 events: the runtime bench, ADR-0085) */
  writeAmplification: 15,
} as const;

const arg = (name: string): string | undefined => process.argv.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3);
const dist = arg('dist') ?? join(import.meta.dirname, '..', 'apps', 'web', 'dist');

const brotli = (buf: Buffer): number => brotliCompressSync(buf, { params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_SIZE_HINT]: buf.length } }).length;

/** ADR-0222: the content hashes in `assets/` names (`name-<8>.ext`, vite.config.ts), blanked to one placeholder in
 *  what's compressed. Vite renames every chunk on a changed file's import path up to the entry, and brotli packs the
 *  new names better or worse by chance: up to ~0.2 KB on the first screen with no byte of code changed (ADR-0216
 *  #1522, #1553), more than some ratchets had to spare. Blanked, a rename moves no gated number. Raw sizes stay real. */
export function hashMask(names: readonly string[]): (buf: Buffer) => Buffer {
  const hashes = new Set<string>();
  for (const n of names) {
    const m = /-([\w-]{8})\.[a-z0-9]+$/.exec(n);
    if (m?.[1]) hashes.add(m[1]);
  }
  if (hashes.size === 0) return (buf) => buf;
  // a hash is [A-Za-z0-9_-] only: nothing in it to escape; latin1 maps each byte to one char and back
  const re = new RegExp(`-(?:${[...hashes].join('|')})\\.`, 'g');
  return (buf) => Buffer.from(buf.toString('latin1').replace(re, '-00000000.'), 'latin1');
}

const kb = (n: number): string => `${(n / 1024).toFixed(1)} KB`;
/** A miss in exact bytes: `kb` rounds to 0.1 KB, so a build 212 B over read "167.0 KB br > 167.0 KB". */
const by = (got: number, max: number): string => `(+${got - max} B)`;

/** A budget this close (or closer) without a miss is said, not failed: the next change will likely tip it. */
export const NEAR_BUDGET_B = 512;

export interface Measured {
  /** index.html's own files (its module script, modulepreloads and stylesheets): gated at BUDGETS */
  entry: { js: { files: string[]; raw: number; br: number }; css: { files: string[]; raw: number; br: number } };
  /** the largest look's, each on its own (JS and CSS may come from different looks; listed in --json, not gated: the
   *  gate reads `entry` and `looks`); index.html's own files when no look was measured */
  initialJs: { files: string[]; raw: number; br: number };
  initialCss: { files: string[]; raw: number; br: number };
  /** each look's own, when the first screen was measured in a browser */
  looks?: Partial<Record<Look, { js: { files: string[]; raw: number; br: number }; css: { files: string[]; raw: number; br: number } }>>;
  lazy: { file: string; br: number }[];
  lazyCss: { file: string; br: number }[];
}

/** The files the first load fetches, read from index.html's tags. */
export function initialFiles(html: string): { js: string[]; css: string[] } {
  const js = new Set<string>();
  const css = new Set<string>();
  for (const m of html.matchAll(/<script\b[^>]*type="module"[^>]*\bsrc="([^"]+)"/g)) if (m[1]) js.add(m[1]);
  for (const m of html.matchAll(/<link\b[^>]*rel="modulepreload"[^>]*\bhref="([^"]+)"/g)) if (m[1]) js.add(m[1]);
  for (const m of html.matchAll(/<link\b[^>]*rel="stylesheet"[^>]*\bhref="([^"]+)"/g)) if (m[1]) css.add(m[1]);
  return { js: [...js], css: [...css] };
}

/** `loaded`: what each look's first screen fetched (tools/first-screen.ts); without it, index.html's tags alone. */
export function measure(dir: string, loaded?: Partial<Record<Look, Loaded>>): Measured {
  const html = readFileSync(join(dir, 'index.html'), 'utf8');
  const tags = initialFiles(html);
  const read = (url: string): Buffer => readFileSync(join(dir, url.replace(/^\//, '')));
  const assets = existsSync(join(dir, 'assets')) ? readdirSync(join(dir, 'assets')).map((f) => `assets/${f}`) : [];
  const mask = hashMask(assets);
  const br = (buf: Buffer): number => brotli(mask(buf));
  const sum = (urls: string[]): { files: string[]; raw: number; br: number } => {
    let raw = 0;
    let b = 0;
    for (const u of urls) {
      const buf = read(u);
      raw += buf.length;
      b += br(buf);
    }
    return { files: urls, raw, br: b };
  };
  const looks: Measured['looks'] = {};
  for (const look of LOOKS) {
    const l = loaded?.[look];
    if (l) looks[look] = { js: sum([...l.js]), css: sum([...l.css]) };
  }
  const worst = (k: 'js' | 'css'): { files: string[]; raw: number; br: number } | undefined =>
    Object.values(looks).reduce<{ files: string[]; raw: number; br: number } | undefined>((w, x) => (x && (!w || x[k].br > w.br) ? x[k] : w), undefined);
  // what any look loaded first is not lazy
  const initial = new Set([...tags.js, ...tags.css, ...Object.values(looks).flatMap((x) => (x ? [...x.js.files, ...x.css.files] : []))].map((u) => u.replace(/^\//, '')));
  const later = (ext: string): { file: string; br: number }[] =>
    assets
      .filter((f) => f.endsWith(ext) && !initial.has(f))
      .map((file) => ({ file, br: br(readFileSync(join(dir, file))) }))
      .sort((a, b) => b.br - a.br);
  const entry = { js: sum(tags.js), css: sum(tags.css) };
  return { entry, initialJs: worst('js') ?? entry.js, initialCss: worst('css') ?? entry.css, ...(loaded && { looks }), lazy: later('.js'), lazyCss: later('.css') };
}

/** Each budget the build misses, in words: index.html's own files against `budgets`, each measured look's first screen
 *  against its ratchet. */
export function overBudget(
  m: Measured,
  budgets: { initialJsBr: number; initialCssBr: number } = BUDGETS,
  firstScreen: Readonly<Record<Look, LookBudget>> = FIRST_SCREEN_BUDGETS,
  lazy: readonly LazyChunkBudget[] = LAZY_CHUNK_BUDGETS,
  lazyMax: number = LAZY_CHUNK_MAX_BR,
): string[] {
  const over: string[] = [];
  for (const c of m.lazy) {
    const own = lazy.find((b) => b.pattern.test(c.file));
    const max = own?.brMax ?? lazyMax;
    if (c.br > max) over.push(`lazy chunk ${own ? `${own.name} ` : ''}${c.file.replace('assets/', '')} ${kb(c.br)} br > ${kb(max)} ${by(c.br, max)}`);
  }
  const first = new Set([...m.entry.js.files, ...LOOKS.flatMap((look) => m.looks?.[look]?.js.files ?? [])].map((f) => f.replace(/^\//, '')));
  for (const b of lazy) if (b.neverFirst) for (const f of first) if (b.pattern.test(f)) over.push(`${b.name} chunk ${f.replace('assets/', '')} is on the first screen: it loads lazily only`);
  for (const [name, got, max] of gated(m, budgets, firstScreen)) if (got > max) over.push(`${name} ${kb(got)} br > ${kb(max)} ${by(got, max)}`);
  return over;
}

/** Every gated number against its budget: [name, brotli bytes, budget], the entry first, then each measured look. */
function gated(m: Measured, budgets: { initialJsBr: number; initialCssBr: number }, firstScreen: Readonly<Record<Look, LookBudget>>): [string, number, number][] {
  const out: [string, number, number][] = [
    ['initial JS', m.entry.js.br, budgets.initialJsBr],
    ['initial CSS', m.entry.css.br, budgets.initialCssBr],
  ];
  for (const look of LOOKS) {
    const x = m.looks?.[look];
    if (!x) continue;
    out.push([`first screen JS (${look})`, x.js.br, firstScreen[look].jsBr], [`first screen CSS (${look})`, x.css.br, firstScreen[look].cssBr]);
  }
  return out;
}

/** Each budget met with less than NEAR_BUDGET_B to spare, in words: a warning, never a miss (a ratchet that is nearly
 *  full is the cue to cut before the next change fails CI). */
export function nearBudget(
  m: Measured,
  budgets: { initialJsBr: number; initialCssBr: number } = BUDGETS,
  firstScreen: Readonly<Record<Look, LookBudget>> = FIRST_SCREEN_BUDGETS,
  lazy: readonly LazyChunkBudget[] = LAZY_CHUNK_BUDGETS,
  lazyMax: number = LAZY_CHUNK_MAX_BR,
): string[] {
  const near = (got: number, max: number): boolean => got <= max && max - got <= NEAR_BUDGET_B;
  const out: string[] = [];
  for (const [name, got, max] of gated(m, budgets, firstScreen)) if (near(got, max)) out.push(`${name} ${kb(got)} br is ${max - got} B under its ${kb(max)} budget`);
  for (const c of m.lazy) {
    const own = lazy.find((b) => b.pattern.test(c.file));
    const max = own?.brMax ?? lazyMax;
    if (near(c.br, max)) out.push(`lazy chunk ${own ? `${own.name} ` : ''}${c.file.replace('assets/', '')} ${kb(c.br)} br is ${max - c.br} B under its ${kb(max)} ceiling`);
  }
  return out;
}

/** The job summary: every gated number against its budget, then the largest lazy chunks (markdown). */
export function summary(m: Measured, budgets: { initialJsBr: number; initialCssBr: number } = BUDGETS, firstScreen: Readonly<Record<Look, LookBudget>> = FIRST_SCREEN_BUDGETS, top = 10): string {
  const row = (name: string, got: { br: number; raw: number; files: string[] }, max: number): string =>
    `| ${name} | ${kb(got.br)} | ${kb(max)} | ${kb(got.raw)} | ${got.files.length} | ${got.br > max ? `❌ over by ${kb(got.br - max)} ${by(got.br, max)}` : max - got.br <= NEAR_BUDGET_B ? `⚠️ ${max - got.br} B under` : '✅'} |`;
  const lazy = (list: { file: string; br: number }[]): string =>
    list.length === 0 ? 'none' : list.slice(0, top).map((l) => `\`${l.file.replace('assets/', '')}\` ${kb(l.br)}`).join(', ');
  return [
    '### Bundle budgets (ADR-0011, ADR-0105)',
    '',
    '| | brotli | budget | raw | files | |',
    '|---|---:|---:|---:|---:|---|',
    ...LOOKS.flatMap((look) => {
      const x = m.looks?.[look];
      return x ? [row(`first screen JS (${look})`, x.js, firstScreen[look].jsBr), row(`first screen CSS (${look})`, x.css, firstScreen[look].cssBr)] : [];
    }),
    row('initial JS', m.entry.js, budgets.initialJsBr),
    row('initial CSS', m.entry.css, budgets.initialCssBr),
    '',
    ...(m.looks ? [`First screen: a ratchet toward ${kb(budgets.initialJsBr)} JS / ${kb(budgets.initialCssBr)} CSS (ADR-0105 §4). Initial: index.html's own files.`, ''] : []),
    `Lazy JS: ${m.lazy.length} chunks, largest ${lazy(m.lazy)}.`,
    '',
    `Lazy CSS: ${m.lazyCss.length} sheets, largest ${lazy(m.lazyCss)}.`,
    '',
  ].join('\n');
}

async function main(): Promise<void> {
  if (!existsSync(join(dist, 'index.html'))) {
    console.error(`budgets: no build at ${relative(process.cwd(), dist)} (npm run build --workspace @wisp/web)`);
    process.exitCode = 1;
    return;
  }
  let loaded: Awaited<ReturnType<typeof firstScreen>> | undefined;
  if (!process.argv.includes('--entry-only'))
    try {
      loaded = await firstScreen(dist);
    } catch (err) {
      // no Chrome, a look that never marked: a failure the job shows, never a silent pass
      const why = `the first screen wasn't measured: ${err instanceof Error ? err.message : String(err)}`;
      const to = arg('summary') ?? process.env['GITHUB_STEP_SUMMARY'];
      if (to) appendFileSync(to, `### Bundle budgets (ADR-0011, ADR-0105)\n\n❌ ${why}\n`);
      console.error(`${process.env['GITHUB_ACTIONS'] ? '::error title=Bundle budget::' : ''}${why}`);
      process.exitCode = 1;
      return;
    }
  const m = measure(dist, loaded);
  const over = overBudget(m);
  const to = arg('summary') ?? process.env['GITHUB_STEP_SUMMARY'];
  if (to) appendFileSync(to, summary(m));
  if (process.argv.includes('--json')) {
    console.log(JSON.stringify({ ...m, budgets: BUDGETS, firstScreenBudgets: FIRST_SCREEN_BUDGETS, over, near: nearBudget(m) }, null, 2));
  } else {
    const line = (name: string, x: { br: number; raw: number; files: string[] }, max: number): void =>
      console.log(`${name.padEnd(28)} ${kb(x.br).padStart(9)} br  (${kb(x.raw)} raw, ${x.files.length} files)  budget ${kb(max)}`);
    for (const look of LOOKS) {
      const x = m.looks?.[look];
      if (!x) continue;
      line(`first screen JS (${look})`, x.js, FIRST_SCREEN_BUDGETS[look].jsBr);
      line(`first screen CSS (${look})`, x.css, FIRST_SCREEN_BUDGETS[look].cssBr);
    }
    line('initial JS', m.entry.js, BUDGETS.initialJsBr);
    line('initial CSS', m.entry.css, BUDGETS.initialCssBr);
    console.log(`lazy chunks  ${m.lazy.length}, largest: ${m.lazy.slice(0, 5).map((l) => `${l.file.replace('assets/', '')} ${kb(l.br)}`).join(', ') || 'none'}`);
    console.log(`lazy CSS     ${m.lazyCss.length}, largest: ${m.lazyCss.slice(0, 5).map((l) => `${l.file.replace('assets/', '')} ${kb(l.br)}`).join(', ') || 'none'}`);
    // a GitHub annotation on the run as well as the log line
    for (const o of over) console.error(`${process.env['GITHUB_ACTIONS'] ? '::error title=Bundle budget::' : ''}OVER BUDGET: ${o}`);
    for (const n of nearBudget(m)) console.error(`${process.env['GITHUB_ACTIONS'] ? '::warning title=Bundle budget::' : ''}NEAR BUDGET: ${n}`);
  }
  process.exitCode = over.length > 0 ? 1 : 0;
}

/** The script's own limit, past first-screen's deadline and its cleanup: whatever still runs then, the script says so
 *  and exits 1 (its exit handler takes Chrome's process group down), so a hang never eats the CI job. */
export const SCRIPT_DEADLINE_MS = FIRST_SCREEN_DEADLINE_MS + 60_000;
/** how long the script may still run once it's done: a handle left open (a server, a socket) is a bug, said, not a hang */
const EXIT_GRACE_MS = 10_000;

if (import.meta.filename === process.argv[1]) {
  const fail = (why: string): never => {
    console.error(`${process.env['GITHUB_ACTIONS'] ? '::error title=Bundle budget::' : ''}${why}`);
    process.exit(1);
  };
  const backstop = setTimeout(() => fail(`budgets: not done in ${SCRIPT_DEADLINE_MS / 1000} s: stopped`), SCRIPT_DEADLINE_MS);
  backstop.unref();
  await main();
  clearTimeout(backstop);
  setTimeout(() => fail(`budgets: still running ${EXIT_GRACE_MS / 1000} s after it finished (something left open): stopped`), EXIT_GRACE_MS).unref();
}
