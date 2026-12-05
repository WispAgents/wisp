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
import { fakeTimers, fakeTransport } from './helpers.ts';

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

// R1-05/R1-06 (phone release QA): a signed-in cold start read and synced every saved computer's rows (740 tasks of one
// never opened), and Crew showed another computer's crew. With rows: 'home' only the Current computer's are read; another
// computer's come the first time something watches it, and the one that stops being Current shows nothing once
// nothing watches it.
test('rows_home_reads_only_the_current_computer_then_another_when_it_is_watched', async () => {
  const p = await earlierRun();
  const studio = peerId('studio');
  const laptop = peerId('laptop');
  const client = createClient({ clientId: 'c1', build: 'test', home: studio, width: 390, persist: p, timers: fakeTimers(1_700_000_000_000), history: memoryHistory('/'), rows: 'home' });
  await client.start(['studio', 'laptop', 'mini'].map((n) => ({ peer: peerId(n), name: n, transport: fakeTransport() })));
  assert.deepEqual(client.entities.keys('session')(), ['studio:s1'], 'only the Current computer at start');
  const shell = client.scope.child('studio-shell');
  client.peers.watch(studio, 'list', shell);
  const laptopShell = client.scope.child('laptop-shell');
  client.peers.watch(laptop, 'list', laptopShell);
  for (const until = Date.now() + 2_000; client.entities.keys('session')().length < 2 && Date.now() < until; ) await new Promise((r) => setTimeout(r, 1));
  assert.deepEqual([...client.entities.keys('session')()].sort(), ['laptop:s1', 'studio:s1'], 'read once something watches it');
  client.setHome(laptop);
  assert.ok(client.entities.keys('session')().includes('studio:s1' as never), 'kept while its screen still watches it');
  shell.dispose();
  assert.deepEqual(client.entities.keys('session')(), ['laptop:s1'], 'the computer that stopped being Current shows nothing once unwatched');
  client.dispose();
});

// R1-06 follow-up: releasing the computer that stopped being Current deleted its saved rows too, so switching back
// painted nothing until the network answered. Only memory is freed: the saved rows stay, and the next watch reads them.
test('rows_home_keeps_the_released_computers_saved_rows_and_reads_them_when_watched_again', async () => {
  const p = await earlierRun();
  const studio = peerId('studio');
  const laptop = peerId('laptop');
  const client = createClient({ clientId: 'c1', build: 'test', home: studio, width: 390, persist: p, timers: fakeTimers(1_700_000_000_000), history: memoryHistory('/'), rows: 'home' });
  await client.start(['studio', 'laptop'].map((n) => ({ peer: peerId(n), name: n, transport: fakeTransport() })));
  const shell = client.scope.child('studio-shell');
  client.peers.watch(studio, 'list', shell);
  client.setHome(laptop);
  shell.dispose();
  assert.deepEqual(client.entities.keys('session')(), [], 'out of memory');
  await client.flush();
  assert.equal((await p.entries('rows:studio')).length, 1, 'still saved');
  client.setHome(studio);
  client.peers.watch(studio, 'list', client.scope.child('studio-again'));
  for (const until = Date.now() + 2_000; client.entities.keys('session')().length < 1 && Date.now() < until; ) await new Promise((r) => setTimeout(r, 1));
  assert.deepEqual(client.entities.keys('session')(), ['studio:s1'], 'painted from the saved rows on the way back');
  client.dispose();
});
