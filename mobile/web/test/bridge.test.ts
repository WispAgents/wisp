import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createClient, type SessionId } from '@wisp/client';
import { capacitorBridge, exposePlugins, sshFailure, type CapacitorLike } from '../src/bridge.ts';
import { back } from '../src/boot.ts';
import { fromV1, migrateV1 } from '../src/migrate.ts';
import { PHONE } from '../src/peers.ts';
import { fakeBridge } from './helpers.ts';

function fakeCapacitor(answers: Record<string, unknown>) {
  const calls: [string, string, unknown][] = [];
  const listeners = new Map<string, (d: unknown) => void>();
  let removed = 0;
  const cap: CapacitorLike = {
    isNativePlatform: () => true,
    nativePromise: async (plugin, method, args) => {
      calls.push([plugin, method, args]);
      return answers[method];
    },
    addListener: (plugin, event, fn) => {
      listeners.set(`${plugin}.${event}`, fn);
      return { remove: () => (removed += 1) };
    },
  };
  return { cap, calls, listeners, removed: () => removed };
}

test('capacitorBridge calls WispSsh through Capacitor’s native bridge and reads its answers safely', async () => {
  const f = fakeCapacitor({
    list: { computers: [{ id: 'a', kind: 'ssh', name: 'Studio', target: 'me@studio', port: 4477 }, { id: 'g', kind: 'grid', url: 'https://mo.grid', token: 't' }, { id: 'z', kind: 'carrier-pigeon' }, { kind: 'ssh' }] },
    connect: { kind: 'ssh', port: 5001, token: 'wlt', name: 'Studio', peer: 'studio-1f3a' },
  });
  const b = capacitorBridge(f.cap);
  assert.deepEqual(await b.list(), [
    { id: 'a', kind: 'ssh', name: 'Studio', target: 'me@studio', port: 4477 },
    { id: 'g', kind: 'grid', name: 'g', url: 'https://mo.grid' },
  ], 'a token in the list is never read');
  assert.deepEqual(await b.connect('a', { password: 'pw' }), { kind: 'ssh', port: 5001, token: 'wlt', name: 'Studio', peer: 'studio-1f3a' });
  await b.disconnect('a');
  await b.save({ id: 'a', peer: 'studio-1f3a' });
  assert.deepEqual(f.calls.slice(1), [
    ['WispSsh', 'connect', { id: 'a', password: 'pw' }],
    ['WispSsh', 'disconnect', { id: 'a' }],
    ['WispSsh', 'saveComputer', { computer: { id: 'a', peer: 'studio-1f3a' } }],
  ]);
});

test('a connect answer with no port is refused, not guessed', async () => {
  const b = capacitorBridge(fakeCapacitor({ connect: { kind: 'ssh', token: '' } }).cap);
  await assert.rejects(b.connect('a'), /no port/);
});

test('events: tunnel states, Back, and a tapped notification’s target; removing a listener removes it natively', async () => {
  const f = fakeCapacitor({});
  const b = capacitorBridge(f.cap);
  const seen: unknown[] = [];
  const off = b.onTunnel((e) => seen.push(e));
  b.onBack(() => seen.push('back'));
  b.onOpen((t) => seen.push(t));
  f.listeners.get('WispSsh.tunnel')?.({ id: 'a', state: 'ready', line: '@@wisp open 2.0.0' });
  f.listeners.get('WispSsh.back')?.({});
  f.listeners.get('WispSsh.open')?.({ target: '{"to":"main","main":{"kind":"home"}}' });
  f.listeners.get('WispSsh.open')?.({ target: 'not json' });
  assert.deepEqual(seen, [{ id: 'a', state: 'ready', line: '@@wisp open 2.0.0' }, 'back', { to: 'main', main: { kind: 'home' } }]);
  off();
  await new Promise((r) => setImmediate(r));
  assert.equal(f.removed(), 1);
});

test('outside the app the bridge says so instead of hanging', async () => {
  await assert.rejects(capacitorBridge(undefined).list(), /not in the Android app/);
});

// IOS-04: the iPhone app offered SSH computers that never connect, and a Stay connected switch that did nothing. Its
// native side lists no trustHostKey/setStayConnected, so the bridge says it has no SSH, and a call to a method it
// doesn't list is refused at once (Capacitor iOS never answers one: it would hang).
test('the_iphone_app_has_no_ssh_and_an_unlisted_method_is_refused_not_left_pending', async () => {
  const f = fakeCapacitor({ list: { computers: [] } });
  const ios: CapacitorLike = { ...f.cap, PluginHeaders: [{ name: 'WispSsh', methods: [{ name: 'list' }, { name: 'connect' }, { name: 'openInApp' }] }] };
  const b = capacitorBridge(ios);
  assert.equal(b.ssh, false);
  assert.deepEqual(await b.list(), []);
  await assert.rejects(b.setStayConnected(true), /not in this app/);
  assert.deepEqual(f.calls.map((c) => c[1]), ['list'], 'setStayConnected never reached the native side');
  const android: CapacitorLike = { ...f.cap, PluginHeaders: [{ name: 'WispSsh', methods: [{ name: 'list' }, { name: 'trustHostKey' }, { name: 'setStayConnected' }] }] };
  assert.equal(capacitorBridge(android).ssh, true);
  assert.equal(capacitorBridge(f.cap).ssh, true, 'no headers (a preview): everything');
});

// ADR-0179 §2-3: the iPhone app with SSH lists trustHostKey (SSH) and setSshEnabled (opt-in), never setStayConnected;
// Android lists no setSshEnabled, so its SSH has no switch; a preview (no headers) has no switch either.
test('the_iphone_apps_ssh_is_read_from_its_plugin_and_is_opt_in', async () => {
  const f = fakeCapacitor({ getSshEnabled: { on: false }, setSshEnabled: { on: true }, publicKey: { publicKey: 'ssh-ed25519 AAAA wisp-phone' } });
  const ios: CapacitorLike = { ...f.cap, PluginHeaders: [{ name: 'WispSsh', methods: ['list', 'connect', 'trustHostKey', 'getSshEnabled', 'setSshEnabled', 'publicKey'].map((name) => ({ name })) }] };
  const b = capacitorBridge(ios);
  assert.equal(b.ssh, true);
  assert.equal(b.sshSwitch, true);
  assert.equal(await b.sshEnabled?.(), false);
  assert.equal(await b.setSshEnabled?.(true), true);
  assert.equal(await b.publicKey?.('s1'), 'ssh-ed25519 AAAA wisp-phone');
  await assert.rejects(b.setStayConnected(true), /not in this app/, 'no Stay connected: iOS has no foreground service');
  const android: CapacitorLike = { ...f.cap, PluginHeaders: [{ name: 'WispSsh', methods: [{ name: 'trustHostKey' }, { name: 'setStayConnected' }] }] };
  assert.equal(capacitorBridge(android).sshSwitch, false);
  assert.equal(capacitorBridge(f.cap).sshSwitch, false, 'no headers (a preview): no switch');
});

test('exposePlugins fills Capacitor.Plugins for the shell’s androidPlatform, leaving real ones alone', async () => {
  const f = fakeCapacitor({ openExternal: undefined, schedule: { notifications: [] } });
  const own = { share: async () => 'mine' };
  f.cap.Plugins = { Share: own };
  exposePlugins(f.cap, ['WispSsh', 'LocalNotifications', 'Share']);
  await f.cap.Plugins['WispSsh']?.['openExternal']?.({ url: 'https://trywisp.dev' });
  await f.cap.Plugins['LocalNotifications']?.['schedule']?.({ notifications: [{ id: 1, title: 'Done' }] });
  assert.equal(f.cap.Plugins['Share'], own);
  assert.deepEqual(f.calls, [
    ['WispSsh', 'openExternal', { url: 'https://trywisp.dev' }],
    ['LocalNotifications', 'schedule', { notifications: [{ id: 1, title: 'Done' }] }],
  ]);
});

test('v1’s computers: SSH ones keep their target, port and key; v1’s npx command becomes the v2 binary; grid accounts bring their computers', () => {
  assert.deepEqual(fromV1({ id: 'k3', target: 'me@studio:2222', port: 4478, keyId: 'key1', command: 'npx -y wisp-agents@latest', lastUsed: 1 }), [
    { id: 'k3', kind: 'ssh', name: 'studio', target: 'me@studio:2222', port: 4478, keyId: 'key1' },
  ]);
  assert.deepEqual(fromV1({ id: 'k4', name: 'Lab', target: 'me@lab', command: 'node ~/wisp/bin/wisp.js' })[0], { id: 'k4', kind: 'ssh', name: 'Lab', target: 'me@lab', command: 'node ~/wisp/bin/wisp.js' });
  assert.deepEqual(fromV1({ id: 'g1', kind: 'grid', grid: 'https://grid.trywisp.dev', url: 'https://mo.grid.trywisp.dev', handle: 'mo', name: 'wisp Cloud', token: 'dev', computers: [{ id: 'c9', name: 'Studio', url: 'https://studio--mo.grid.trywisp.dev', online: true }, { id: 'bad' }] }), [
    { id: 'g1', kind: 'grid', name: 'wisp Cloud', url: 'https://mo.grid.trywisp.dev', token: 'dev', grid: 'https://grid.trywisp.dev' },
    { id: 'g1.c9', kind: 'grid', name: 'Studio', url: 'https://studio--mo.grid.trywisp.dev', token: 'dev', computer: 'c9', grid: 'https://grid.trywisp.dev' },
  ]);
  assert.deepEqual(fromV1({ id: 'g2', kind: 'grid', url: 'https://x', token: 'dev', signedOut: true }), [], 'signed out: nothing to reach it with');
  assert.deepEqual(fromV1({ name: 'no id' }), []);
});

test('migrateV1 copies them once, skipping ones already on the device, then deletes v1’s list', async () => {
  const v1 = JSON.stringify([{ id: 'a', target: 'me@a' }, { id: 'b', target: 'me@b' }]);
  const store = new Map<string, string>([['wisp.machines', v1]]);
  const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v), removeItem: (k: string) => void store.delete(k) };
  const bridge = fakeBridge([{ id: 'a', kind: 'ssh', name: 'kept', target: 'me@a' }]);
  assert.equal(await migrateV1(storage, bridge), 1);
  assert.deepEqual(bridge.computers.map((c) => [c.id, c.name]), [['a', 'kept'], ['b', 'b']]);
  assert.equal(store.has('wisp.machines'), false, 'v1’s list is gone');
  store.set('wisp.machines', v1); // an older build wrote it again
  assert.equal(await migrateV1(storage, bridge), 0, 'only once');
  assert.equal(store.has('wisp.machines'), false);
  store.set('wisp.machines', '{broken');
  store.delete('wisp.machines.v2');
  assert.equal(await migrateV1(storage, bridge), 0, 'a damaged list brings nothing');
});

test('Back closes what is open; with nothing left it leaves the app', () => {
  const bridge = fakeBridge();
  const client = createClient({ clientId: 'p', build: 'test', home: PHONE, width: 390 });
  client.nav.navigate({ t: 'openTask', id: 'ssh-a:s1' as SessionId });
  assert.equal(client.nav.nav().main.kind, 'task');
  back(client, bridge);
  assert.equal(bridge.leaves, 0, 'it closed the task');
  assert.equal(client.nav.nav().main.kind, 'home');
  back(client, bridge);
  assert.equal(bridge.leaves, 1, 'nothing left: the app goes behind');
  client.dispose();
});

test('Back on New task (a held page over the list) goes back to the list, never out of the app', () => {
  const bridge = fakeBridge();
  const client = createClient({ clientId: 'p', build: 'test', home: PHONE, width: 390 });
  let open = true; // App's launcher: New task over Home, held while it's up
  const let_go = client.nav.holdBack?.(() => open && !(open = false));
  assert.ok(let_go, 'the client lets a page hold Back');
  back(client, bridge);
  assert.equal(open, false, 'the edge swipe closed New task');
  assert.equal(bridge.leaves, 0, 'and stayed in the app, on the list');
  let_go();
  back(client, bridge);
  assert.equal(bridge.leaves, 1, 'nothing held, nothing open: the app goes behind');
  client.dispose();
});

test('a held page lets an overlay over it close first, and an in-app Back asks the holder too', () => {
  const bridge = fakeBridge();
  const client = createClient({ clientId: 'p', build: 'test', home: PHONE, width: 390 });
  let open = true;
  const stop = client.nav.holdBack?.(() => client.nav.nav().overlays.length === 0 && open && !(open = false));
  client.plugin('t').registerView({ id: 't.sheet', slot: 'overlay', parse: () => null });
  client.nav.navigate({ t: 'openOverlay', overlay: { kind: 'sheet', id: 't.sheet' as never, params: null } });
  assert.equal(client.nav.nav().overlays.length, 1);
  back(client, bridge);
  assert.equal(client.nav.nav().overlays.length, 0, 'the overlay closed first');
  assert.equal(open, true, 'New task stays under it');
  client.nav.navigate({ t: 'back' });
  assert.equal(open, false, 'a back intent (keys, a button) closes New task as the swipe does');
  stop?.();
  client.dispose();
});

test('an_ssh_failure_reads_as_its_reason: the key refused asks for the password, the rest in plain words (R1-02)', () => {
  // Tunnel.java's messages, as the connect's rejection (and the peer's status) carries them
  assert.equal(sshFailure('Authentication failed: the machine refused this phone’s key.'), 'password');
  assert.equal(sshFailure('Authentication failed: the machine refused this phone’s key and the password.'), 'wrongPassword');
  assert.equal(sshFailure('@@wisp fail ssh Authentication failed: the machine refused this phone’s key.'), 'password');
  assert.equal(sshFailure('Couldn’t resolve studio.local.'), 'noHost');
  assert.equal(sshFailure('Connection refused by 10.0.2.2:22.'), 'refused');
  assert.equal(sshFailure('Timed out reaching 10.255.255.1:22.'), 'unreachable');
  assert.equal(sshFailure('10.255.255.1 is unreachable from this phone.'), 'unreachable');
  assert.equal(sshFailure('This computer’s key changed: it is now SHA256:abc.'), 'keyChanged');
  assert.equal(sshFailure('wisp didn’t start: exit 127'), 'other');
});

// R2-01: with a menu, sheet or dialog open, Back closed it AND went back a page (from the Tasks ⋮ menu, out of the app)
test('Back with a menu, sheet or dialog open closes only that: no page back, never out of the app', () => {
  const bridge = fakeBridge();
  const client = createClient({ clientId: 'p', build: 'test', home: PHONE, width: 390 });
  client.nav.navigate({ t: 'openTask', id: 'ssh-a:s1' as SessionId });
  let layers = 2; // a Stop dialog over the task's ⋮ sheet
  const closeTop = (): boolean => layers > 0 && (layers--, true);
  back(client, bridge, undefined, closeTop);
  back(client, bridge, undefined, closeTop);
  assert.equal(layers, 0, 'each Back closed one overlay');
  assert.equal(client.nav.nav().main.kind, 'task', 'and the task stayed open under them');
  back(client, bridge, undefined, closeTop);
  assert.equal(client.nav.nav().main.kind, 'home', 'nothing open: Back closes the task');
  layers = 1; // the Tasks ⋮ menu on the list
  back(client, bridge, undefined, closeTop);
  assert.equal(bridge.leaves, 0, 'the menu closed and the app stayed');
  back(client, bridge, undefined, closeTop);
  assert.equal(bridge.leaves, 1);
  client.dispose();
});
