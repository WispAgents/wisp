// The first paint waits on storage before anything draws (plan §4.6.9); on a phone each IndexedDB read is a round trip
// of its own. These tests pin how many reads stand one behind another: a read's round is one more than the latest
// round that had finished when it started, so reads issued together share a round and the count never depends on
// timing.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createClient } from '../src/client.ts';
import { loadFirstPaint } from '../src/first-paint.ts';
import { peerId } from '../src/ids.ts';
import { memoryHistory } from '../src/nav-url.ts';
import { memoryPersist, type Persist } from '../src/persist.ts';
import { fakeTimers } from './helpers.ts';

/** `inner` behind reads that each take a macrotask, counting the rounds they stand in */
function rounded(inner: Persist): Persist & { rounds(): number } {
  let finished = 0; // the latest round that has finished
  let deepest = 0;
  const read =
    <A extends unknown[], R>(fn: (...a: A) => Promise<R>) =>
    async (...a: A): Promise<R> => {
      const round = finished + 1;
      deepest = Math.max(deepest, round);
      await new Promise((r) => setTimeout(r, 0));
      const out = await fn(...a);
      finished = Math.max(finished, round);
      return out;
    };
  return {
    get: read((ns: string, key: string) => inner.get(ns, key)),
    entries: read((ns: string) => inner.entries(ns)),
    namespaces: read((prefix: string) => inner.namespaces(prefix)),
    write: (b) => inner.write(b),
    clear: (ns) => inner.clear(ns),
    rounds: () => deepest,
  };
}

/** what an earlier run left: three computers' rows and links, two computers' drafts, a setting and the last place */
async function earlierRun(): Promise<Persist> {
  const p = memoryPersist();
  const peers = ['studio', 'laptop', 'mini'];
  await p.write([
    ...peers.flatMap((peer) => [
      { ns: `rows:${peer}`, key: `session\u0000${peer}:s1`, value: { e: 'session', key: `${peer}:s1`, v: { id: 's1', title: `On ${peer}` }, topics: ['list'] } },
      { ns: 'link', key: peer, value: { epoch: 'e1', cursor: 7, synced: ['list'] } },
    ]),
    { ns: 'drafts:studio', key: 'studio:s1\u0000prompt', value: 'half a thought' },
    { ns: 'drafts:laptop', key: 'laptop:s1\u0000prompt', value: 'another' },
    { ns: 'nav', key: 'last', value: '/' },
  ]);
  return p;
}

test('first_paint_reads_every_computer_in_two_rounds', async () => {
  const p = rounded(await earlierRun());
  const saved = await loadFirstPaint(p);
  assert.deepEqual([...saved.keys()].sort(), ['laptop', 'mini', 'studio']);
  assert.equal(saved.get(peerId('mini'))?.rows.length, 1);
  assert.equal(saved.get(peerId('studio'))?.link?.cursor, 7, 'each computer keeps the cursor saved with its rows');
  // links ‖ namespaces, then every computer's rows: 2, not 2 + one per computer
  assert.equal(p.rounds(), 2);
});

test('client_start_reads_rows_drafts_settings_and_place_together', async () => {
  const p = rounded(await earlierRun());
  const client = createClient({ clientId: 'c1', build: 'test', home: peerId('studio'), width: 390, persist: p, timers: fakeTimers(1_700_000_000_000), history: memoryHistory('/') });
  await client.start([]);
  assert.equal(client.entities.keys('session')().length, 3, 'every cached task');
  assert.equal(client.drafts.get('studio:s1', 'prompt')(), 'half a thought');
  assert.equal(client.drafts.get('laptop:s1', 'prompt')(), 'another');
  // rows (2) ‖ drafts (2) ‖ settings (1) ‖ the last place (1), then the pending commands: 3 rounds before the first
  // paint; one after another they were 8
  assert.ok(p.rounds() <= 3, `the first paint stood behind ${p.rounds()} storage rounds`);
  client.dispose();
});
