// How long a sandbox takes, from Send to the agent's first answer, on a real wisp and a real provider:
//
//   node spikes/sandbox-bench/bench.mjs --url http://127.0.0.1:4810 --home ~/.wisp-dev --cwd ~/code/app
//     [--dest <destination>]  where (none: the grid)           [--runs 3]
//     [--agent claude --model haiku]                            [--no-reply]  stop once the task is made
//     [--save grid]           writes results/<name>.json        [--against grid]  exit 1 when a median is slower
//
// It sends `sandbox.start` as New task does and reads the launch's own row (read-only, from the home's wisp.db) for
// each step: make (the provider makes the box), wake (it boots and its link is up), copy (the project goes in), start
// (the task is made there); then `reply`, the turn's first words. Every sandbox it made is deleted, also after a failure.
import { randomUUID } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { DatabaseSync } from 'node:sqlite';
import { parseArgs } from 'node:util';

const { values: o } = parseArgs({
  options: {
    url: { type: 'string', default: 'http://127.0.0.1:4810' },
    home: { type: 'string', default: '~/.wisp-dev' },
    cwd: { type: 'string' },
    dest: { type: 'string' },
    runs: { type: 'string', default: '3' },
    agent: { type: 'string', default: 'claude' },
    model: { type: 'string', default: 'haiku' },
    'no-reply': { type: 'boolean', default: false },
    save: { type: 'string' },
    against: { type: 'string' },
  },
});
const STEPS = ['make', 'wake', 'copy', 'start'];
const LIMIT_MS = 240_000;
/** slower than the saved median by both of these is a regression: a real provider is never quiet */
const SLACK = { ratio: 1.25, ms: 750 };
const home = o.home.replace(/^~/, homedir());
const db = new DatabaseSync(`${home}/wisp.db`, { readOnly: true });
const row = db.prepare('SELECT state, step, error, peer, task FROM sandbox_v_launch WHERE id = ?');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const result = (name) => new URL(`./results/${name}.json`, import.meta.url);

async function cmd(name, args, peer = '') {
  const r = await fetch(`${o.url}${peer && `/api/peer/${peer}`}/api/cmd`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'idempotency-key': randomUUID() },
    body: JSON.stringify({ cmd: name, args }),
  });
  const v = await r.json();
  if (!v.ok) throw new Error(`${name}: ${JSON.stringify(v.error ?? v)}`);
  return v.result;
}

/** The turn's first words, or its end. */
async function firstWords(peer, task, until) {
  while (performance.now() < until) {
    const turns = await cmd('runtime.turns', { id: task }, peer).catch(() => []);
    const t = turns.at(-1);
    if (t?.status === 'error') throw new Error(`the turn failed: ${JSON.stringify(t).slice(0, 400)}`);
    if (t && (t.live || t.text || t.report || t.summary || (t.status && t.status !== 'running'))) return;
    await sleep(50);
  }
  throw new Error('no answer in time');
}

async function once() {
  const id = `bench-${randomUUID().slice(0, 8)}`;
  const launch = { prompt: 'Reply with the word ok.', cwd: o.cwd, agent: o.agent, model: o.model, title: id, mode: 'auto' };
  if (o.dest) launch.destination = o.dest;
  const t0 = performance.now();
  await cmd('sandbox.start', { id, ...launch });
  const times = {};
  let at = t0;
  let step = 'make';
  let seen;
  try {
    for (;;) {
      seen = row.get(id) ?? seen;
      const now = performance.now();
      if (seen?.state === 'failed' || seen?.state === 'signin') throw new Error(`${seen.state} at ${seen.step}: ${seen.error}`);
      const next = seen?.state === 'started' ? 'done' : seen?.step;
      if (next && next !== step) {
        times[step] = Math.round(now - at);
        [at, step] = [now, next];
      }
      if (next === 'done') break;
      if (now - t0 > LIMIT_MS) throw new Error(`still at ${step} after ${LIMIT_MS / 1000} s`);
      await sleep(10);
    }
    times.ready = Math.round(performance.now() - t0);
    if (!o['no-reply']) {
      await firstWords(seen.peer, seen.task, t0 + LIMIT_MS);
      times.reply = Math.round(performance.now() - t0);
    }
    return times;
  } finally {
    if (seen?.peer) await cmd('sandbox.drop', { machine: seen.peer }).catch((e) => console.error(`not deleted: ${e.message}`));
    await cmd('sandbox.dismiss', { id }).catch(() => {});
  }
}

const median = (xs) => xs.toSorted((a, b) => a - b)[Math.floor((xs.length - 1) / 2)];
const runs = [];
for (let i = 0; i < Number(o.runs); i++) {
  const t = await once();
  runs.push(t);
  console.log(`run ${i + 1}  ${Object.entries(t).map(([k, v]) => `${k} ${(v / 1000).toFixed(1)}s`).join('  ')}`);
}
const keys = [...STEPS, 'ready', 'reply'].filter((k) => runs.every((r) => r[k] !== undefined));
const med = Object.fromEntries(keys.map((k) => [k, median(runs.map((r) => r[k]))]));
console.log(`median ${keys.map((k) => `${k} ${(med[k] / 1000).toFixed(1)}s`).join('  ')}`);
if (o.save) {
  const version = (await (await fetch(`${o.url}/api/health`)).json()).version;
  writeFileSync(result(o.save), `${JSON.stringify({ version, at: new Date().toISOString().slice(0, 10), median: med, runs }, null, 2)}\n`);
}
if (o.against) {
  const was = JSON.parse(readFileSync(result(o.against), 'utf8')).median;
  const slow = keys.filter((k) => was[k] !== undefined && med[k] > was[k] * SLACK.ratio && med[k] - was[k] > SLACK.ms);
  for (const k of slow) console.error(`${k}: ${med[k]} ms, was ${was[k]} ms`);
  if (slow.length > 0) process.exitCode = 1;
}
