import assert from 'node:assert/strict';
import { test } from 'node:test';
import { PeerDown, type Frame } from '@wisp/client';
import { bridgeTransport, gridAsleep, HOLD_MS, HOLDS_KEY, keepHolds, releaseHold } from '../src/transport.ts';
import { fakeBridge, fakeServer, welcome } from './helpers.ts';

const params = { client_id: 'c1', proto_min: '2', proto_max: '2' };

/** opens one connection and reads its first frame */
async function first(iter: AsyncIterable<Frame>): Promise<Frame | undefined> {
  for await (const f of iter) return f;
  return undefined;
}

test('each connect asks the bridge again: a tunnel back on a new port is followed', async () => {
  const bridge = fakeBridge();
  bridge.answers = [
    { kind: 'ssh', port: 5001, token: 'wlt_1', name: 'Studio' },
    { kind: 'ssh', port: 5002, token: 'wlt_1', name: 'Studio' },
  ];
  const srv = fakeServer();
  const t = bridgeTransport(bridge, { id: 'studio', kind: 'ssh' }, { fetch: srv.fetch });
  assert.equal(t.kind, 'ssh');
  assert.equal(t.wake, undefined, 'an SSH computer has nothing to wake');
  for (const port of [5001, 5002]) {
    const ctl = new AbortController();
    const frame = first(t.connect(params, ctl.signal));
    await new Promise((r) => setImmediate(r));
    srv.streams.at(-1)?.frame(null, welcome());
    assert.equal((await frame)?.messages[0]?.t, 'welcome');
    assert.match(srv.requests.at(-1)?.url ?? '', new RegExp(`^http://127\\.0\\.0\\.1:${port}/api/events\\?`));
    ctl.abort();
  }
  assert.deepEqual(bridge.connects, ['studio', 'studio']);
});

test('the token goes as a Bearer header on the stream and on every post, with the stream’s client id', async () => {
  const bridge = fakeBridge();
  bridge.answers = [{ kind: 'ssh', port: 5001, token: 'wlt_secret', name: 'Studio' }];
  const srv = fakeServer();
  const t = bridgeTransport(bridge, { id: 'studio', kind: 'ssh' }, { fetch: srv.fetch });
  const ctl = new AbortController();
  // the stream stays open while posting: posts go where an open stream went (first() would end it, and a post after
  // the stream ended is refused, not sent down a closed connection)
  const stream = t.connect(params, ctl.signal)[Symbol.asyncIterator]();
  const frame = stream.next();
  await new Promise((r) => setImmediate(r));
  srv.streams[0]?.frame(null, welcome());
  await frame;
  await t.post({ t: 'sub', topic: 'list' }, ctl.signal);
  const [get, post] = srv.requests;
  assert.equal(get?.headers['authorization'], 'Bearer wlt_secret');
  assert.equal(get?.headers['accept'], 'text/event-stream');
  assert.equal(post?.method, 'POST');
  assert.equal(post?.url, 'http://127.0.0.1:5001/api/events');
  assert.equal(post?.headers['authorization'], 'Bearer wlt_secret');
  assert.equal(post?.headers['x-wisp-client'], 'c1');
  assert.deepEqual(JSON.parse(post?.body ?? ''), { t: 'sub', topic: 'list' });
  ctl.abort();
  await stream.return?.(undefined);
  await assert.rejects(t.post({ t: 'sub', topic: 'list' }, ctl.signal), PeerDown, 'a stream that ended takes no more posts');
});

test('a wisp with no token (older, or none written yet) gets no authorization header', async () => {
  const bridge = fakeBridge();
  bridge.answers = [{ kind: 'ssh', port: 4477, token: '', name: 'Studio' }];
  const srv = fakeServer();
  const ctl = new AbortController();
  const it = bridgeTransport(bridge, { id: 'studio', kind: 'ssh' }, { fetch: srv.fetch }).connect(params, ctl.signal);
  const frame = first(it);
  await new Promise((r) => setImmediate(r));
  srv.streams[0]?.frame(null, welcome());
  await frame;
  assert.equal('authorization' in (srv.requests[0]?.headers ?? {}), false);
  ctl.abort();
});

test('a bridge that can’t reach the computer is PeerDown unreachable, with its reason; nothing is fetched', async () => {
  const bridge = fakeBridge();
  bridge.answers = [new Error('Connection refused by studio:22.')];
  const srv = fakeServer();
  const t = bridgeTransport(bridge, { id: 'studio', kind: 'ssh' }, { fetch: srv.fetch });
  await assert.rejects(first(t.connect(params, new AbortController().signal)), (err: unknown) => {
    assert.ok(err instanceof PeerDown);
    assert.equal(err.status, 'unreachable');
    assert.equal(err.message, 'Connection refused by studio:22.');
    return true;
  });
  assert.equal(srv.requests.length, 0);
  await assert.rejects(t.post({ t: 'sub', topic: 'list' }, new AbortController().signal), PeerDown, 'no stream: nowhere to post');
});

test('a grid computer: its https address with the device token; asleep only for 503 + asleep, wake asks its health', async () => {
  const bridge = fakeBridge();
  bridge.answers = [{ kind: 'grid', base: 'https://mo.grid.test', token: 'dev-1', name: 'wisp Cloud' }];
  const srv = fakeServer();
  srv.reply = (r) => (r.url.includes('/api/events?') ? { status: 503, body: '{"asleep":true}' } : undefined);
  const t = bridgeTransport(bridge, { id: 'cloud', kind: 'grid' }, { fetch: srv.fetch });
  assert.equal(t.kind, 'grid');
  await assert.rejects(first(t.connect(params, new AbortController().signal)), (err: unknown) => err instanceof PeerDown && err.status === 'asleep');
  assert.match(srv.requests[0]?.url ?? '', /^https:\/\/mo\.grid\.test\/api\/events\?/);
  assert.equal(srv.requests[0]?.headers['authorization'], 'Bearer dev-1');
  srv.reply = (r) => (r.url.includes('/api/events?') ? { status: 503, body: '{"error":"It’s still waking up.","waking":true}' } : undefined);
  await assert.rejects(first(t.connect(params, new AbortController().signal)), (err: unknown) => err instanceof PeerDown && err.status === 'unreachable');
  await t.wake?.(new AbortController().signal);
  const health = srv.requests.at(-1);
  assert.equal(health?.url, 'https://mo.grid.test/api/health');
  assert.equal(health?.headers['authorization'], 'Bearer dev-1');
  srv.reply = () => ({ status: 401, body: '{"error":"Sign in again."}' });
  await assert.rejects(t.wake?.(new AbortController().signal) ?? Promise.resolve(), /Signed out of wisp Cloud/);
});

test('gridAsleep: only a 503 that says asleep', () => {
  assert.equal(gridAsleep(503, '{"asleep":true}'), true);
  assert.equal(gridAsleep(503, '{"waking":true}'), false);
  assert.equal(gridAsleep(503, 'Service Unavailable'), false);
  assert.equal(gridAsleep(502, '{"asleep":true}'), false);
});

test('an_older_wisp_says_update', async () => {
  const { createClient, peerId } = await import('@wisp/client');
  const { phonePeers, PHONE } = await import('../src/peers.ts');
  const { fakeTimers, settle, ssh } = await import('./helpers.ts');
  const clock = fakeTimers();
  const bridge = fakeBridge([ssh('a', { peer: 'studio-1f3a', name: 'Studio' })]);
  bridge.answers = [{ kind: 'ssh', port: 5001, token: 't', name: 'Studio' }];
  const srv = fakeServer();
  const client = createClient({ clientId: 'phone-1', build: 'test', home: PHONE, width: 390, timers: clock });
  await client.start(await phonePeers(bridge, undefined, { fetch: srv.fetch }));
  await settle(clock);
  // a wisp whose protocol window ends before the app's begins: it says so instead of half working
  srv.streams[0]?.frame(null, welcome('studio-1f3a', { proto_min: 1, proto_max: 1 }));
  await settle(clock);
  assert.deepEqual(client.peers.status(peerId('studio-1f3a'))(), { kind: 'incompatible', reason: 'Update wisp on Studio', update: 'peer', command: 'npm install -g wisp-agents@latest' });
  clock.advance(10 * 60_000);
  await settle(clock);
  assert.equal(srv.streams.length, 1, 'no retry loop against a wisp it cannot speak to');
  client.dispose();
});

test('a route call (an attached file’s POST /uploads) goes to the computer with its token, connected or not', async () => {
  const bridge = fakeBridge();
  bridge.answers = [{ kind: 'ssh', port: 5001, token: 'wlt_secret', name: 'Studio' }];
  const srv = fakeServer();
  srv.reply = (r) => (r.url.includes('/api/uploads') ? { status: 200, body: '{"id":"u1","name":"a.png","mime":"image/png","size":3}' } : undefined);
  const t = bridgeTransport(bridge, { id: 'studio', kind: 'ssh' }, { fetch: srv.fetch });
  assert.ok(t.request && t.events, 'the phone reaches plugin routes');
  const res = await t.request({ method: 'POST', path: '/uploads?name=a.png&type=image%2Fpng', body: 'abc', contentType: 'application/octet-stream' }, new AbortController().signal);
  assert.equal(res.status, 200);
  assert.equal(JSON.parse(res.text).id, 'u1');
  const up = srv.requests.at(-1);
  assert.equal(up?.method, 'POST');
  assert.equal(up?.url, 'http://127.0.0.1:5001/api/uploads?name=a.png&type=image%2Fpng');
  assert.equal(up?.headers['authorization'], 'Bearer wlt_secret');
  assert.equal(up?.headers['content-type'], 'application/octet-stream');
  assert.deepEqual(bridge.connects, ['studio']);
});

test('mediaUrl: a tunnel gives its local address; the grid signs every path asked in one tick, in one POST', async () => {
  const tunnel = fakeBridge();
  tunnel.answers = [{ kind: 'ssh', port: 5003, token: '', name: 'Studio' }];
  const st = bridgeTransport(tunnel, { id: 'studio', kind: 'ssh' }, { fetch: fakeServer().fetch });
  const signal = new AbortController().signal;
  assert.equal(await st.mediaUrl?.('/api/sessions/s1/file?path=a.png', signal), 'http://127.0.0.1:5003/api/sessions/s1/file?path=a.png');

  const bridge = fakeBridge();
  bridge.answers = [{ kind: 'grid', base: 'https://mo.grid.test', token: 'wgd_dev', name: 'wisp Cloud' }];
  const srv = fakeServer();
  srv.reply = (r) => {
    if (!r.url.endsWith('/_grid/media')) return undefined;
    const { paths } = JSON.parse(r.body ?? '{}') as { paths: string[] };
    return { status: 200, body: JSON.stringify({ exp: 1, urls: paths.map((p) => `${p}&_gs=sig`) }) };
  };
  const gt = bridgeTransport(bridge, { id: 'cloud', kind: 'grid' }, { fetch: srv.fetch });
  const [a, b] = await Promise.all([gt.mediaUrl?.('/api/sessions/s1/file?path=a.png', signal), gt.mediaUrl?.('/api/sessions/s1/file?path=b.png', signal)]);
  assert.equal(a, 'https://mo.grid.test/api/sessions/s1/file?path=a.png&_gs=sig');
  assert.equal(b, 'https://mo.grid.test/api/sessions/s1/file?path=b.png&_gs=sig');
  const posts = srv.requests.filter((r) => r.url.endsWith('/_grid/media'));
  assert.equal(posts.length, 1, 'one POST for the pictures of one answer');
  assert.equal(posts[0]?.method, 'POST');
  assert.equal(posts[0]?.headers['authorization'], 'Bearer wgd_dev');

  srv.reply = (r) => (r.url.endsWith('/_grid/media') ? { status: 401, body: '{}' } : undefined);
  await assert.rejects(gt.mediaUrl?.('/api/uploads/u1', signal) ?? Promise.resolve(), /HTTP 401/);
});

// ADR-0199: a My Stuff app opened at the phone's own localhost (a blank frame). Over SSH the tunnel forwards the app's
// port (its own origin, in the frame); through the grid, a one-time link to its preview address, for the in-app browser
test('pageUrl: an app opens through the ssh tunnel s own forward, or the grid s preview link in the browser adr_0199', async () => {
  const signal = new AbortController().signal;
  const tunnel = fakeBridge();
  tunnel.answers = [{ kind: 'ssh', port: 5003, token: 't', name: 'Studio' }];
  const asked: [string, number][] = [];
  tunnel.forward = async (id, port) => (asked.push([id, port]), port);
  const st = bridgeTransport(tunnel, { id: 'studio', kind: 'ssh' }, { fetch: fakeServer().fetch });
  assert.deepEqual(await st.pageUrl?.(47639, '/', signal), { url: 'http://127.0.0.1:47639/', open: 'frame' });
  assert.deepEqual(asked, [['studio', 47639]]);
  // an older native side, with no forward: says so instead of a blank frame
  delete tunnel.forward;
  await assert.rejects(st.pageUrl?.(47639, '/', signal) ?? Promise.resolve(), /Update the wisp app/);
  // a machine reached through the computer (`via`): its loopback isn't this tunnel's
  tunnel.forward = async (_id, port) => port;
  const via = bridgeTransport(tunnel, { id: 'studio', kind: 'ssh' }, { via: '/api/peer/m1' });
  await assert.rejects(via.pageUrl?.(47639, '/', signal) ?? Promise.resolve(), /open only on it/);

  const bridge = fakeBridge();
  bridge.answers = [{ kind: 'grid', base: 'https://studio--mo.grid.test', token: 'wgd_dev', name: 'Studio' }];
  const srv = fakeServer();
  const link = 'https://p47639--studio--mo.grid.test/_grid/auth?t=wgt_1&r=%2F';
  srv.reply = (r) => (r.url.includes('/_grid/preview?') ? { status: 200, body: JSON.stringify({ url: link }) } : undefined);
  const gt = bridgeTransport(bridge, { id: 'cloud', kind: 'grid' }, { fetch: srv.fetch });
  assert.deepEqual(await gt.pageUrl?.(47639, '/', signal), { url: link, open: 'browser' });
  const ask = srv.requests.find((r) => r.url.includes('/_grid/preview?'));
  assert.equal(ask?.url, 'https://studio--mo.grid.test/_grid/preview?port=47639&path=%2F');
  assert.equal(ask?.headers['authorization'], 'Bearer wgd_dev');
  assert.equal(ask?.headers['accept'], 'application/json');
  // the grid's refusal in its own words; an older grid (a redirect, no JSON) says it can't yet
  srv.reply = (r) => (r.url.includes('/_grid/preview?') ? { status: 400, body: JSON.stringify({ error: 'No preview for that port here.' }) } : undefined);
  await assert.rejects(gt.pageUrl?.(47639, '/', signal) ?? Promise.resolve(), /No preview for that port here/);
  srv.reply = (r) => (r.url.includes('/_grid/preview?') ? { status: 200, body: '<html>' } : undefined);
  await assert.rejects(gt.pageUrl?.(47639, '/', signal) ?? Promise.resolve(), /can’t show its pages here yet/);
});

// R2-08: an SSH computer that refused the phone was asked again every 15–60 s, and one never reached the same, each a
// new SSH connect in the background. Held now: the sync's retries fail at once with the same reason until you act.
async function down(t: ReturnType<typeof bridgeTransport>): Promise<string> {
  try {
    await first(t.connect(params, new AbortController().signal));
  } catch (err) {
    return err instanceof PeerDown ? err.message : String(err);
  }
  return 'connected';
}

test('a_computer_that_wants_a_password_is_not_asked_again_until_you_act', async () => {
  const bridge = fakeBridge();
  const refused = 'Authentication failed: the machine refused this phone’s key and the password.';
  bridge.answers = [new Error(refused)];
  let now = 1_000;
  const t = bridgeTransport(bridge, { id: 'held-pw', kind: 'ssh' }, { now: () => now });
  assert.equal(await down(t), refused);
  now += 24 * 3600_000;
  assert.equal(await down(t), refused, 'the same reason, so the row still asks for the password');
  assert.equal(bridge.connects.length, 1, 'never asked the native side again');
  releaseHold('held-pw'); // you signed in, opened it, or trusted its key
  assert.equal(await down(t), refused);
  assert.equal(bridge.connects.length, 2);
});

test('a_computer_never_reached_waits_longer_each_time_and_one_that_answered_keeps_the_usual_backoff', async () => {
  const bridge = fakeBridge();
  bridge.answers = [new Error('Timed out reaching 10.255.255.1:22.')];
  let now = 1_000;
  const t = bridgeTransport(bridge, { id: 'held-far', kind: 'ssh' }, { now: () => now });
  await down(t);
  now += (HOLD_MS[0] ?? 0) - 1;
  await down(t);
  assert.equal(bridge.connects.length, 1, 'held for the first minute');
  now += 1;
  await down(t);
  assert.equal(bridge.connects.length, 2);
  now += (HOLD_MS[1] ?? 0) - 1;
  await down(t);
  assert.equal(bridge.connects.length, 2, 'then five minutes');

  const srv = fakeServer();
  const b2 = fakeBridge();
  b2.answers = [{ kind: 'ssh', port: 5003, token: 't', name: 'Mac' }, new Error('Timed out reaching mac:22.')];
  const t2 = bridgeTransport(b2, { id: 'answered-once', kind: 'ssh' }, { fetch: srv.fetch, now: () => now });
  const ctl = new AbortController();
  const f = first(t2.connect(params, ctl.signal));
  await new Promise((r) => setImmediate(r));
  srv.streams.at(-1)?.frame(null, welcome());
  await f;
  ctl.abort();
  await down(t2);
  await down(t2);
  assert.equal(b2.connects.length, 3, 'away for now, not held: every retry asks');
});

test('a_grid_computer_is_never_held', async () => {
  const bridge = fakeBridge();
  bridge.answers = [new Error('Signed out of wisp Cloud: sign in to the grid again')];
  const t = bridgeTransport(bridge, { id: 'held-grid', kind: 'grid' }, { now: () => 5 });
  await down(t);
  await down(t);
  assert.equal(bridge.connects.length, 2);
});

// Leftover of R2-08: the holds lived in memory, so an app started again tried each held computer again (a computer that
// needs a password: a new SSH connect on every start). They are kept, bounded, and read back at the next start.
test('a_hold_outlives_the_app_and_a_release_or_an_answer_drops_it_from_the_store', async () => {
  const store = new Map<string, string>();
  const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
  keepHolds(storage);
  const refused = 'Authentication failed: the machine refused this phone’s key and the password.';
  const bridge = fakeBridge();
  bridge.answers = [new Error(refused)];
  await down(bridgeTransport(bridge, { id: 'kept-pw', kind: 'ssh' }, { now: () => 1_000 }));
  const keptOf = (): unknown => (JSON.parse(store.get(HOLDS_KEY) ?? '[]') as [string, unknown][]).find(([id]) => id === 'kept-pw')?.[1];
  assert.deepEqual(keptOf(), { until: null, reason: refused, fails: 1 }, 'for good: until null');
  // the next start: a fresh copy of the module (its own empty holds) reads them back and asks nothing
  const next = (await import(`../src/transport.ts?run=${Date.now()}`)) as typeof import('../src/transport.ts');
  next.keepHolds(storage);
  const again = fakeBridge();
  const t = next.bridgeTransport(again, { id: 'kept-pw', kind: 'ssh' }, { now: () => 2_000 });
  assert.equal(await down(t), refused);
  assert.equal(again.connects.length, 0, 'held from the start: the native side was never asked');
  next.releaseHold('kept-pw'); // you signed in
  assert.equal(keptOf(), undefined, 'released: not kept');
  // a broken store is no hold
  store.set(HOLDS_KEY, '{nope');
  assert.doesNotThrow(() => keepHolds(storage));
  keepHolds(undefined);
});
