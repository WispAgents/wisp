// ADR-0180: the iPhone registers its APNs token with the grid's relay once, then pairs each computer it reaches with
// the relay's handle and its own public key, so finished / asks notes reach it with wisp closed.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { FetchLike, PeerId } from '@wisp/client';
import { loadPush, phonePush, PUSH_KEY, type PairArgs, type PhonePushDeps } from '../src/push.ts';
import { memoryStorage } from './helpers.ts';

const TOKEN = 'a1b2c3d4'.repeat(8);
const KEY = 'k'.repeat(43);
const GRID = 'https://grid.trywisp.dev';
const laptop = 'laptop' as PeerId;
const box = 'box' as PeerId;

function relay(answers: (body: Record<string, unknown>) => { status: number; body: unknown }) {
  const calls: { url: string; auth: string; body: Record<string, unknown> }[] = [];
  const fetch: FetchLike = async (url, init) => {
    const body = JSON.parse(String(init.body)) as Record<string, unknown>;
    calls.push({ url, auth: init.headers['authorization'] ?? '', body });
    const a = answers(body);
    return { ok: a.status < 300, status: a.status, body: null, text: async () => JSON.stringify(a.body) };
  };
  return { fetch, calls };
}

function deps(o: Partial<PhonePushDeps> & { native?: PhonePushDeps['native'] } = {}) {
  const paired: [PeerId, PairArgs][] = [];
  const unpaired: [PeerId, string][] = [];
  const r = relay(() => ({ status: 200, body: { handle: 'wph_handle_one_0000000' } }));
  const storage = memoryStorage();
  const d: PhonePushDeps = {
    native: async () => ({ token: TOKEN, publicKey: KEY }),
    account: async () => ({ grid: GRID, token: 'device-token' }),
    fetch: r.fetch,
    storage,
    pair: async (peer, a) => (paired.push([peer, a]), { id: `dev-${peer}` }),
    unpair: async (peer, id) => void unpaired.push([peer, id]),
    device: 'iPhone',
    ...o,
  };
  return { d, paired, unpaired, calls: r.calls, storage };
}

test('a_fake_apns_token_registers_with_the_relay_once_and_each_computer_is_paired_with_its_handle_and_key', async () => {
  const { d, paired, calls, storage } = deps();
  const p = phonePush(d);
  await p.enable([laptop, box]);
  assert.equal(calls.length, 1);
  assert.equal(calls[0]?.url, `${GRID}/api/push/register`);
  assert.equal(calls[0]?.auth, 'Bearer device-token', 'the phone’s own wisp Cloud sign-in');
  assert.deepEqual(calls[0]?.body, { platform: 'ios', token: TOKEN });
  assert.deepEqual(paired, [
    [laptop, { handle: 'wph_handle_one_0000000', publicKey: KEY, platform: 'ios', device: 'iPhone', relay: GRID }],
    [box, { handle: 'wph_handle_one_0000000', publicKey: KEY, platform: 'ios', device: 'iPhone', relay: GRID }],
  ]);
  assert.equal(p.state(), 'on');
  assert.deepEqual(loadPush(storage)?.paired, { laptop: 'dev-laptop', box: 'dev-box' });
  // the next launch: the same token and key register nothing again; computers pair again (idempotent by handle)
  const again = phonePush({ ...d });
  await again.enable([laptop]);
  assert.equal(calls.length, 1, 'no second register for the same token');
  assert.equal(paired.length, 3);
  // the same run: a computer coming back live isn't paired twice
  await again.enable([laptop]);
  assert.equal(paired.length, 3);
});

test('a_refreshed_apns_token_keeps_the_relay_handle_and_a_new_key_pairs_every_computer_again', async () => {
  const { d, paired, calls, storage } = deps();
  await phonePush(d).enable([laptop]);
  let token = 'ffff0000'.repeat(8);
  const p = phonePush({ ...d, native: async () => ({ token, publicKey: KEY }) });
  await p.enable([laptop]);
  assert.deepEqual(calls[1]?.body, { platform: 'ios', token, handle: 'wph_handle_one_0000000' }, 'names its handle so the relay keeps it');
  assert.equal(paired.length, 2);
  token = TOKEN;
  const rekeyed = phonePush({ ...d, native: async () => ({ token, publicKey: 'z'.repeat(43) }) });
  await rekeyed.enable([laptop]);
  assert.equal(loadPush(storage)?.publicKey, 'z'.repeat(43));
  assert.equal(paired.at(-1)?.[1].publicKey, 'z'.repeat(43));
});

test('nothing_registers_before_notifications_are_allowed_or_without_a_wisp_cloud_account', async () => {
  for (const o of [{ native: async () => ({ state: 'prompt' }) }, { native: async () => ({ state: 'denied' }) }, { account: async () => undefined }]) {
    const { d, paired, calls } = deps(o);
    const p = phonePush(d);
    await p.enable([laptop]);
    assert.equal(calls.length + paired.length, 0);
    assert.equal(p.state(), 'off');
  }
  const { native: _n, ...rest } = deps().d;
  const android = phonePush(rest);
  assert.equal(android.state(), 'none', 'an app without pushToken (Android today) never starts');
  await android.enable([laptop]);
});

test('a_relay_that_refuses_says_failed_so_settings_keeps_the_while_open_words', async () => {
  const r = relay(() => ({ status: 503, body: { error: 'unavailable' } }));
  const { d, paired } = deps({ fetch: r.fetch });
  const p = phonePush(d);
  await p.enable([laptop]);
  assert.equal(p.state(), 'failed');
  assert.equal(paired.length, 0);
  const old = deps({ pair: async () => Promise.reject(new Error('unknown command push.pair')) });
  const q = phonePush(old.d);
  await q.enable([laptop]);
  assert.equal(q.state(), 'failed', 'no computer took the pairing');
});

test('turning_the_switch_off_unpairs_each_computer_it_paired', async () => {
  const { d, unpaired, paired, storage } = deps();
  const p = phonePush(d);
  await p.enable([laptop, box]);
  await p.disable([laptop, box]);
  assert.deepEqual(unpaired, [
    [laptop, 'dev-laptop'],
    [box, 'dev-box'],
  ]);
  assert.deepEqual(loadPush(storage)?.paired, {});
  assert.equal(p.state(), 'off');
  await p.enable([laptop]);
  assert.equal(paired.length, 3, 'on again: paired again');
  assert.ok(storage.getItem(PUSH_KEY));
});

test('a_tapped_push_note_opens_its_task_by_its_key_here_and_anything_else_opens_nothing', async () => {
  const { pushedTarget } = await import('../src/boot.ts');
  const key = (id: string): string => `box:${id}`;
  assert.deepEqual(pushedTarget({ task: '019a' }, key), { to: 'main', main: { kind: 'task', id: 'box:019a' } });
  for (const t of [null, {}, { task: '' }, { task: 3 }, 'x']) assert.equal(pushedTarget(t, key), undefined);
});
