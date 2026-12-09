import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createClient, createScope, defineCommand, entityKey, peerId, type EntityKey } from '@wisp/client';
import type { Mutate } from '@wisp/protocol';
import { followComputers, followSandboxes, peerOf, phonePeers, PHONE, sandboxesOf } from '../src/peers.ts';
import { fakeBridge, fakeServer, fakeTimers, grid, settle, ssh, welcome } from './helpers.ts';

test('a computer’s peer id: its wisp’s own once known, else derived from the saved entry', () => {
  assert.equal(peerOf(ssh('k3x9ab')), 'ssh-k3x9ab');
  assert.equal(peerOf(grid('acct.c1')), 'grid-acct.c1');
  assert.equal(peerOf(ssh('k3x9ab', { peer: 'studio-1f3a' })), 'studio-1f3a');
  assert.equal(peerOf(ssh('a b/c')), 'ssh-a-b-c', 'only the characters a peer id may hold');
  assert.equal(peerOf(ssh('x', { peer: 'not ok!' })), 'ssh-x', 'a bad learnt id is not used');
  assert.equal(peerOf(ssh('x', { peer: PHONE })), 'ssh-x', 'never the phone’s own home id');
});

test('phonePeers: one peer per saved computer, with its kind of transport; one wisp saved twice stays two peers', async () => {
  const bridge = fakeBridge([ssh('a', { name: 'Studio', peer: 'studio-1f3a' }), grid('cloud', { name: 'wisp Cloud' }), grid('acct.c1', { name: 'Studio (grid)', peer: 'studio-1f3a' })]);
  const peers = await phonePeers(bridge);
  assert.deepEqual(
    peers.map((p) => [p.peer, p.name, p.transport.kind]),
    [
      ['studio-1f3a', 'Studio', 'ssh'],
      ['grid-cloud', 'wisp Cloud', 'grid'],
      ['grid-acct.c1', 'Studio (grid)', 'grid'],
    ],
  );
  assert.equal(typeof peers[1]?.transport.wake, 'function', 'a grid box can be woken');
});

async function started(computers = [ssh('a'), ssh('b')]) {
  const clock = fakeTimers();
  const bridge = fakeBridge(computers);
  bridge.answers = [{ kind: 'ssh', port: 5001, token: 't', name: 'x' }];
  const srv = fakeServer();
  const client = createClient({ clientId: 'phone-1', build: 'test', home: PHONE, width: 390, timers: clock });
  const known = await bridge.list();
  await client.start(await phonePeers(bridge, known, { fetch: srv.fetch }));
  const scope = createScope('follow', clock);
  followComputers(client, bridge, scope, known, { fetch: srv.fetch });
  await settle(clock);
  return { clock, bridge, srv, client, scope };
}

test('followComputers: a computer saved in the app becomes a peer, a forgotten one goes', async () => {
  const { clock, bridge, client } = await started();
  assert.deepEqual(client.peers.list()(), ['ssh-a', 'ssh-b']);
  await bridge.save(grid('cloud'));
  await settle(clock);
  assert.deepEqual(client.peers.list()(), ['ssh-a', 'ssh-b', 'grid-cloud']);
  await bridge.forget('a');
  await settle(clock);
  assert.deepEqual(client.peers.list()(), ['ssh-b', 'grid-cloud']);
  assert.equal(client.peers.status(peerId('ssh-a'))().kind, 'unreachable');
});

test('the first welcome names the wisp: it is saved on the computer and the peer re-keys to it, once', async () => {
  const { clock, bridge, srv, client } = await started([ssh('a')]);
  srv.streams[0]?.frame(null, welcome('studio-1f3a'));
  await settle(clock);
  assert.deepEqual(bridge.saves, [{ id: 'a', peer: 'studio-1f3a' }]);
  await settle(clock);
  assert.deepEqual(client.peers.list()(), ['studio-1f3a']);
  srv.streams.at(-1)?.frame(null, welcome('studio-1f3a'));
  await settle(clock);
  assert.equal(client.peers.status(peerId('studio-1f3a'))().kind, 'online');
  assert.equal(bridge.saves.length, 1, 'known now: not saved again');
});

test('a tunnel back up skips the client’s backoff', async () => {
  const { clock, bridge, srv, client } = await started([ssh('a')]);
  srv.streams[0]?.end(); // the tunnel dropped
  await settle(clock);
  assert.equal(client.peers.status(peerId('ssh-a'))().kind, 'unreachable');
  const before = bridge.connects.length;
  bridge.emit.tunnel({ id: 'a', state: 'ready', line: '@@wisp open 2.0.0' });
  await settle(clock);
  assert.equal(bridge.connects.length, before + 1, 'connected again at once');
});

test('pull_to_refresh_skips_the_backoff', async () => {
  const { clock, bridge, srv, client } = await started([ssh('a'), ssh('b')]);
  for (const st of srv.streams) st.end(); // the phone lost the network: both drop
  await settle(clock);
  bridge.answers = [new Error('Network is unreachable')];
  clock.advance(2_000); // the first wait: tried again, still down
  await settle(clock);
  assert.equal(client.peers.status(peerId('ssh-a'))().kind, 'unreachable', 'backing off: 5 s to the next try');
  const before = bridge.connects.length;
  bridge.answers = [{ kind: 'ssh', port: 5002, token: 't', name: 'x' }];
  client.peers.reconnect(); // the list pulled down (and the me menu's Reconnect, the bar's Retry)
  await settle(clock);
  assert.equal(bridge.connects.length, before + 2, 'every computer, now');
  assert.equal(client.peers.status(peerId('ssh-a'))().kind, 'connecting');
  clock.advance(5_000);
  await settle(clock);
  assert.equal(bridge.connects.length, before + 2, 'the wait it skipped is gone, not a second connect');
});

test('a disposed follower stops following', async () => {
  const { clock, bridge, client, scope } = await started([ssh('a')]);
  scope.dispose();
  await bridge.save(ssh('c'));
  await settle(clock);
  assert.deepEqual(client.peers.list()(), ['ssh-a']);
});

const followUp = defineCommand<{ id: EntityKey; text: string }>({ id: 'session.followUp', owner: (a) => a.id, optimistic: 'none', pending: 'the session.followUp control' });

test('a command run while the computer is down waits, and is sent once it is back, with the same mid and the token', async () => {
  const clock = fakeTimers();
  const bridge = fakeBridge([ssh('a', { peer: 'studio-1f3a' })]);
  bridge.answers = [new Error('Timed out reaching studio:22.'), { kind: 'ssh', port: 5003, token: 'wlt_9', name: 'Studio' }];
  const srv = fakeServer();
  const client = createClient({ clientId: 'phone-1', build: 'test', home: PHONE, width: 390, timers: clock });
  await client.start(await phonePeers(bridge, undefined, { fetch: srv.fetch }));
  await settle(clock);
  const peer = peerId('studio-1f3a');
  assert.deepEqual(client.peers.status(peer)(), { kind: 'unreachable', reason: 'Timed out reaching studio:22.' });

  const done = client.commands.run(followUp, { id: entityKey(peer, 's1'), text: 'ship it' });
  await settle(clock);
  assert.equal(client.commands.pending()().length, 1);
  assert.equal(srv.requests.length, 0, 'nothing sent while it is down');

  clock.advance(30_000); // the client's retry: the tunnel is back, on port 5003
  await settle(clock);
  srv.streams[0]?.frame(null, welcome('studio-1f3a'));
  await settle(clock);
  const posts = srv.requests.filter((r) => r.method === 'POST').map((r) => ({ r, m: JSON.parse(r.body ?? '{}') as Mutate }));
  const sent = posts.find((p) => p.m.t === 'mutate');
  assert.ok(sent, 'the mutate went out after the welcome');
  assert.equal(sent.r.url, 'http://127.0.0.1:5003/api/events');
  assert.equal(sent.r.headers['authorization'], 'Bearer wlt_9');
  assert.equal(sent.m.cmd, 'session.followUp');
  assert.equal(client.commands.pending()()[0]?.mid, sent.m.mid, 'the same idempotency key');

  srv.streams[0]?.frame(4, { t: 'ack', mid: sent.m.mid, seq: 4, result: { ok: true } });
  await settle(clock);
  assert.deepEqual(await done, { ok: true });
  assert.equal(client.commands.pending()().length, 0);
});

test('a computer renamed on the phone keeps its peer and link, and the peer takes the new name', async () => {
  const { clock, bridge, client } = await started([ssh('a', { name: 'Studio' })]);
  const before = client.peers.list()();
  assert.equal(client.peers.name(peerId('ssh-a')), 'Studio');
  await bridge.save({ id: 'a', name: 'Linux box' });
  await settle(clock);
  assert.equal(client.peers.name(peerId('ssh-a')), 'Linux box', 'what the Tasks title and New task read');
  assert.deepEqual(client.peers.list()(), ['ssh-a'], 'the same peer: no reconnect');
  assert.notEqual(client.peers.list()(), before, 'a new list, so names built off it are read again');
});

// ADR-0192: a `/sandbox` task started from the phone runs on the sandbox's own peer; the phone reaches it through the
// computer that keeps it (`/api/peer/<machine>`), as the desktop app does, and lets it go with its row
test('followSandboxes: a computer\u2019s sandbox is a peer reached through that computer, and goes with its row', async () => {
  const { clock, bridge, srv, client } = await started([ssh('a', { peer: 'mac' })]);
  srv.streams[0]?.frame(null, welcome('mac'));
  await settle(clock);
  const scope = createScope('sandboxes', clock);
  followSandboxes(client, bridge, scope, await bridge.list(), { fetch: srv.fetch });
  client.peers.watch(peerId('mac'), 'machines' as never, scope);
  await settle(clock);
  const rows = (vs: { id: string; v: unknown }[]) => vs.map((r) => ({ e: 'machines_peer', id: r.id, v: r.v }));
  srv.streams[0]?.frame(5, {
    t: 'snapshot',
    topic: 'machines',
    seq: 5,
    rows: rows([
      { id: 'm1', v: { id: 'm1', body: { peer: 'this computer', name: 'Run uname', data: { sandbox: '9be6b709', provider: 'sbx' } } } },
      { id: 'studio', v: { id: 'studio', body: { peer: 'studio', name: 'Studio', data: {} } } },
      { id: 'm2', v: { id: 'm2', body: { peer: null, name: 'not up yet', data: { sandbox: 'x' } } } },
    ]),
  } as never);
  await settle(clock);
  assert.deepEqual(client.peers.list()(), ['mac', 'm1'], 'the sandbox alone, once it answers');
  assert.deepEqual([...sandboxesOf(client, peerId('mac'))], ['m1'], 'watched with its computer (the shell\u2019s watchWithHome)');
  assert.deepEqual([...sandboxesOf(client, peerId('cloud'))], [], 'not with another');
  client.peers.reconnect(peerId('m1'));
  await settle(clock);
  assert.ok(
    srv.requests.some((r) => r.url.startsWith('http://127.0.0.1:5001/api/peer/m1/api/events')),
    srv.requests.map((r) => r.url).join('\n'),
  );
  srv.streams[0]?.frame(6, { t: 'snapshot', topic: 'machines', seq: 6, rows: [] } as never);
  await settle(clock);
  assert.deepEqual(client.peers.list()(), ['mac'], 'its row gone, the peer goes');
  scope.dispose();
});
