// The chat feed's TS port (src/feed.ts) against the Rust side's goldens (plugins/runtime/core/tests/goldens/feed/):
// the same steps give the same items and the same rows, field for field. A golden changes only on the Rust side (its
// tests write them); this test then says where the port differs.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { FeedReducer, createTurnFeed, keepRows, project, settledLabel, spliceLive, waitReports, type FeedPrefs, type FeedRow, type FeedStep, type TurnEnd } from '../src/feed.ts';
import { signal } from '../src/signals.ts';

const GOLDENS = new URL('../../../plugins/runtime/core/tests/goldens/feed/', import.meta.url);
const read = <T>(name: string): T => JSON.parse(readFileSync(new URL(name, GOLDENS), 'utf8')) as T;
/** As the Rust side writes it: absent fields left out. */
const plain = (v: unknown): unknown => JSON.parse(JSON.stringify(v));

test('the golden turn reduces to its pinned items', () => {
  const steps = read<FeedStep[]>('turn.steps.json');
  const r = FeedReducer.from(steps, { how: 'cut', at: 60_000 });
  assert.deepEqual(plain(r.items()), read('turn.items.json'));
});

interface Case {
  readonly name: string;
  readonly steps: readonly string[];
  readonly end?: { readonly how: TurnEnd; readonly at: number };
  readonly prefs: FeedPrefs;
}

for (const c of read<Case[]>('rows.cases.json')) {
  test(`golden rows: ${c.name}`, () => {
    const steps = c.steps.flatMap((f) => read<FeedStep[]>(f));
    const r = FeedReducer.from(steps, c.end);
    assert.deepEqual(plain(project(r.items(), c.end === undefined, c.prefs)), read(`rows.${c.name}.json`));
  });
}

/** splitmix-ish, seeded: the same shuffles every run. */
function rng(seed: number): (n: number) => number {
  let s = seed >>> 0;
  return (n) => {
    s = (s + 0x9e3779b9) >>> 0;
    let z = s;
    z = Math.imul(z ^ (z >>> 16), 0x85ebca6b) >>> 0;
    z = Math.imul(z ^ (z >>> 13), 0xc2b2ae35) >>> 0;
    return ((z ^ (z >>> 16)) >>> 0) % n;
  };
}

test('the items depend only on the steps, never their order', () => {
  const steps = [...read<FeedStep[]>('turn.steps.json'), ...read<FeedStep[]>('turn.done.steps.json')];
  const want = plain(FeedReducer.from(steps, { how: 'finished', at: 99_000 }).items());
  const next = rng(7);
  for (let k = 0; k < 200; k++) {
    const s = [...steps, steps[next(steps.length)]!];
    for (let i = s.length - 1; i > 0; i--) {
      const j = next(i + 1);
      [s[i], s[j]] = [s[j]!, s[i]!];
    }
    assert.deepEqual(plain(FeedReducer.from(s, { how: 'finished', at: 99_000 }).items()), want);
  }
});

test('live frames splice by UTF-16 offset, and a skipped frame waits for the stored step', () => {
  let b = spliceLive(undefined, { key: 't:1', after: 3, offset: 0, text: 'ça va 🙂 ' });
  b = spliceLive(b, { key: 't:1', after: 3, offset: 'ça va 🙂 '.length, text: 'bien ' });
  assert.equal(b.text, 'ça va 🙂 bien ');
  // a correction from the middle (masking a value as it became whole)
  b = spliceLive(b, { key: 't:1', after: 3, offset: 3, text: '•••• ' });
  assert.equal(b.text, 'ça •••• ');
  // a frame past what's held: a missed frame; what's held stays
  assert.equal(spliceLive(b, { key: 't:1', after: 3, offset: 50, text: 'x' }).text, 'ça •••• ');
  assert.equal(spliceLive(b, { key: 't:1', after: 3, offset: 8, text: '', end: true }).ended, true);
});

test('a turn feed drops its live block once it ended and the stored step after it is in', () => {
  const running = signal(true);
  const f = createTurnFeed('t9', running);
  f.live([{ key: 't9:1', after: 4, offset: 0, text: 'Hello ' }, { key: 'other:1', after: 1, offset: 0, text: 'not mine' }]);
  assert.equal(f.streaming()?.text, 'Hello ');
  f.live([{ key: 't9:1', after: 4, offset: 6, text: 'world ', end: true }]);
  assert.equal(f.streaming()?.text, 'Hello world ', 'ended, but its stored step is not here yet');
  f.push([{ seq: 4, t: 1, kind: 'thinking' }]);
  assert.notEqual(f.streaming(), undefined, 'a step from before the block began ends nothing');
  f.push([{ seq: 5, t: 2, kind: 'text', text: 'Hello world, done' }]);
  assert.equal(f.streaming(), undefined);
});

test('rows that did not change keep their objects across batches', () => {
  const running = signal(true);
  const f = createTurnFeed('t', running);
  const prefs = signal<FeedPrefs>({ density: 'detailed' });
  const rows = f.rows(prefs);
  f.push([{ seq: 1, t: 1, kind: 'text', text: 'Looking.' }, { seq: 2, t: 2, kind: 'tool', tool: 'read', label: 'Read a', callId: 'r1' }]);
  const a = rows();
  f.push([{ seq: 3, t: 3, kind: 'tool', tool: 'run', label: 'Ran x', callId: 'c1' }]);
  const b = rows();
  assert.equal(b[0], a[0], 'the prose row is the same object');
  assert.equal(b[1], a[1], 'the read group is the same object');
  assert.equal(b.length, 3);
  f.push([{ seq: 4, t: 4, kind: 'tool_output', callId: 'r1', text: 'ok' }]);
  const c = rows();
  assert.notEqual(c[1], b[1], 'the group whose call ended is new');
  assert.equal(c[2], b[2]);
  // nothing changed: the same array
  f.push([{ seq: 4, t: 4, kind: 'tool_output', callId: 'r1', text: 'ok' }]);
  assert.equal(rows(), c);
  // and an item keeps its object until it changes
  const it = f.item(2);
  assert.equal(f.item(2), it);
  f.end('finished', 9);
  assert.notEqual(f.item(3), undefined);
});

test('keepRows keeps the array itself when nothing changed', () => {
  const r: FeedRow[] = [{ id: 1, kind: 'prose', status: 'done', items: [1], t: 1 }];
  assert.equal(keepRows(r, [{ id: 1, kind: 'prose', status: 'done', items: [1], t: 1 }]), r);
});

// the QA round's rules (as plugins/runtime/core/tests/project.rs pins them on the Rust side)
const st = (seq: number, body: Record<string, unknown>): FeedStep => ({ seq, t: seq * 1000, ...body }) as FeedStep;
const call = (seq: number, tool: string, id: string, label = `${tool} ${id}`): FeedStep => st(seq, { kind: 'tool', tool, label, callId: id });

test('a call the stop killed is interrupted, a real failure stays failed', () => {
  const steps = [call(1, 'run', 'c1'), st(2, { kind: 'tool_error', callId: 'c1', text: 'Exit code 137' }), call(3, 'run', 'c2'), st(4, { kind: 'tool_error', callId: 'c2', text: 'exit 1' })];
  assert.deepEqual(FeedReducer.from(steps, { how: 'cut', at: 9000 }).items().map((i) => i.status), ['interrupted', 'failed']);
  assert.equal(FeedReducer.from(steps, { how: 'finished', at: 9000 }).items()[0]?.status, 'failed');
  const late = FeedReducer.from(steps.slice(0, 1), { how: 'cut', at: 9000 });
  late.apply(steps[1]!);
  assert.equal(late.items()[0]?.status, 'interrupted');
});

test('waiting on subagents is a wait line that folds, not a hand-off', () => {
  const steps = [call(1, 'agent', 'w1', 'Waiting on subagents'), st(2, { kind: 'tool_output', callId: 'w1', text: '{"reports":[]}' }), st(3, { kind: 'text', text: 'Both done.' })];
  const r = FeedReducer.from(steps, { how: 'finished', at: 9000 });
  assert.deepEqual([r.items()[0]?.kind, r.items()[0]?.tool], ['tool', 'wait']);
  const rows = project(r.items(), false, {});
  assert.deepEqual(rows.map((x) => x.kind), ['worked', 'answer']);
  assert.equal(rows[0]?.counts, undefined);
});

test('a finished quiet turn folds its trailing thoughts and keeps long prose before its tools', () => {
  const long = 'word '.repeat(120);
  const steps = [st(1, { kind: 'text', text: long }), call(2, 'read', 'r1'), st(3, { kind: 'tool_output', callId: 'r1', text: 'a' }), st(4, { kind: 'thinking', text: 'so' }), st(5, { kind: 'text', text: 'Done.' })];
  const rows = project(FeedReducer.from(steps, { how: 'finished', at: 9000 }).items(), false, { thinking: true });
  // the long prose written first stays above the Worked line (QA r2)
  assert.deepEqual(rows.map((x) => x.kind), ['prose', 'worked', 'answer']);
  assert.deepEqual(rows[1]?.items, [2, 4]);
});

test('quiet while running: the call under way is on the now line only, thoughts and failures never split the group', () => {
  const steps = [call(1, 'read', 'r1'), st(2, { kind: 'tool_output', callId: 'r1', text: 'a' }), st(3, { kind: 'thinking', text: 'hm' }), call(4, 'run', 'c1'), st(5, { kind: 'tool_error', callId: 'c1', text: 'exit 1' }), call(6, 'read', 'r2')];
  const rows = project(FeedReducer.from(steps).items(), true, {});
  assert.deepEqual(rows.map((x) => [x.kind, x.items, x.failed]), [['group', [1, 4], 1], ['now', [6], undefined]]);
  assert.deepEqual(project(FeedReducer.from(steps).items(), true, { density: 'detailed' }).map((x) => x.kind), ['tool', 'thinking', 'tool', 'tool']);
});

test('settledLabel says every clause verb in the past, as feed_words does (QA r3)', () => {
  assert.equal(settledLabel('Print .env and run calculator tests', 'failed'), 'Printed .env and ran calculator tests');
  assert.equal(settledLabel('Read calc.py, grep TODOs, run tests, count notes lines', 'done'), 'Read calc.py, grepped TODOs, ran tests, counted notes lines');
  assert.equal(settledLabel('Run the test suite and Context7', 'done'), 'Ran the test suite and Context7');
  assert.equal(settledLabel('Run tests', 'running'), 'Run tests');
  assert.equal(settledLabel('Editing src/math.py', 'failed'), "Couldn't edit src/math.py", 'it never happened (QA r4)');
  assert.equal(settledLabel('Run tests', 'failed'), 'Ran tests');
  const onlyBlock = JSON.stringify({ reports: [{ subagent: 'task-b', state: 'done', text: '```wisp\n{"blocks":[{"type":"markdown","text":"beta"}]}\n```' }] });
  assert.equal(waitReports(onlyBlock), 'task-b (done): beta', 'a report that is only a block');
});
