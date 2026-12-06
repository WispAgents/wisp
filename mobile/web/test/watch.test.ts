// R2-02 (ADR-0178): the phone holds itself alive while a task on the open computer is still to be heard from, in true
// words, and lets go a few seconds after the last one; the first task you start asks for notifications once.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ASKED_NOTIFY, askNotifyOnce, phoneWatch, STOP_AFTER_MS } from '../src/watch.ts';
import { memoryStorage } from './helpers.ts';

const t = (k: string, v?: Readonly<Record<string, string | number>>): string => `${k}${v ? JSON.stringify(v) : ''}`;

function clock() {
  const due: { at: number; fn: () => void; live: boolean }[] = [];
  let now = 0;
  return {
    timeout: (ms: number, fn: () => void) => {
      const d = { at: now + ms, fn, live: true };
      due.push(d);
      return () => void (d.live = false);
    },
    advance(ms: number) {
      now += ms;
      for (const d of due) if (d.live && d.at <= now) (d.live = false, d.fn());
    },
  };
}

test('a_running_task_holds_the_app_in_words_that_say_how_many_on_which_computer_and_the_last_one_lets_go_after_a_moment', () => {
  const sent: [string, string][] = [];
  const c = clock();
  const on = phoneWatch({ watch: async (title, text) => void sent.push([title, text]), name: () => 'Your cloud wisp', t, timeout: c.timeout }).set;
  on(0);
  assert.deepEqual(sent, [], 'nothing held, nothing to let go');
  on(1);
  assert.deepEqual(sent, [['phone.watch.one{"n":1,"name":"Your cloud wisp"}', 'phone.watch.text']]);
  on(1);
  assert.equal(sent.length, 1, 'the same words are not sent again');
  on(2);
  assert.equal(sent[1]?.[0], 'phone.watch.many{"n":2,"name":"Your cloud wisp"}');
  on(0);
  c.advance(STOP_AFTER_MS - 1);
  assert.equal(sent.length, 2, 'the finish notification goes out first');
  c.advance(1);
  assert.deepEqual(sent[2], ['', ''], 'let go: no notification sits there for an idle computer');
});

test('a_task_starting_again_within_the_moment_keeps_the_hold', () => {
  const sent: string[] = [];
  const c = clock();
  const on = phoneWatch({ watch: async (title) => void sent.push(title), name: () => 'mac', t, timeout: c.timeout }).set;
  on(1);
  on(0);
  on(1);
  c.advance(STOP_AFTER_MS * 2);
  assert.deepEqual(sent, ['phone.watch.one{"n":1,"name":"mac"}']);
});

test('a_native_side_without_it_rejects_and_nothing_breaks', async () => {
  const c = clock();
  let calls = 0;
  const on = phoneWatch({ watch: async () => (calls++, Promise.reject(new Error('not here'))), name: () => 'x', t, timeout: c.timeout }).set;
  on(1);
  await new Promise((r) => setTimeout(r, 0));
  on(0);
  c.advance(STOP_AFTER_MS);
  assert.equal(calls, 1, 'nothing held: nothing to let go');
});

test('a_name_not_known_yet_is_never_an_id_and_the_words_follow_once_it_is', () => {
  const sent: string[] = [];
  const c = clock();
  let name = '';
  const w = phoneWatch({ watch: async (title) => void sent.push(title), name: () => name, t, timeout: c.timeout });
  w.set(2);
  assert.deepEqual(sent, ['phone.watch.manyHere{"n":2,"name":""}']);
  name = 'Mokhless-MacBook-Pro';
  w.refresh();
  assert.deepEqual(sent.at(-1), 'phone.watch.many{"n":2,"name":"Mokhless-MacBook-Pro"}');
  w.set(0);
  w.refresh();
  assert.equal(sent.length, 2, 'nothing watched: a rename sends nothing');
});

function asker(o: { perm: 'granted' | 'denied' | 'prompt' | 'unsupported'; answer?: 'granted' | 'denied'; setting?: unknown }) {
  const storage = memoryStorage();
  const log: string[] = [];
  const ask = askNotifyOnce({
    permission: async () => o.perm,
    request: async () => (log.push('request'), o.answer ?? 'denied'),
    why: () => log.push('why'),
    setting: () => o.setting,
    turnOn: () => log.push('on'),
    storage,
  });
  return { ask, log, storage };
}

test('the_first_task_started_asks_with_a_line_why_and_allowed_turns_notifications_on', async () => {
  const a = asker({ perm: 'prompt', answer: 'granted' });
  await a.ask();
  assert.deepEqual(a.log, ['why', 'request', 'on']);
  await a.ask();
  assert.deepEqual(a.log, ['why', 'request', 'on'], 'asked once');
});

test('a_no_is_kept_and_never_asked_again', async () => {
  const a = asker({ perm: 'prompt', answer: 'denied' });
  await a.ask();
  await a.ask();
  assert.deepEqual(a.log, ['why', 'request']);
  assert.equal(a.storage.getItem(ASKED_NOTIFY), '1');
});

test('blocked_unsupported_or_turned_off_in_settings_asks_nothing', async () => {
  for (const o of [{ perm: 'denied' as const }, { perm: 'unsupported' as const }, { perm: 'prompt' as const, setting: 'off' }]) {
    const a = asker(o);
    await a.ask();
    assert.deepEqual(a.log, [], JSON.stringify(o));
  }
});

test('already_allowed_turns_the_switch_on_unless_it_is_on', async () => {
  const a = asker({ perm: 'granted' });
  await a.ask();
  assert.deepEqual(a.log, ['on']);
  const b = asker({ perm: 'granted', setting: 'on' });
  await b.ask();
  assert.deepEqual(b.log, []);
});

test('a_new_task_sent_from_the_phone_is_seen_once_others_and_ones_left_pending_are_not', async () => {
  const { signal } = await import('@wisp/client');
  const { onNewTask } = await import('../src/watch.ts');
  type P = { mid: string; cmd: string; peer: never; waiting: boolean };
  const p = (mid: string, cmd: string): P => ({ mid, cmd, peer: '' as never, waiting: false });
  const pending = signal<readonly P[]>([p('old', 'runtime.create')]);
  let n = 0;
  const stop = onNewTask(pending, () => n++);
  assert.equal(n, 0, 'left pending by an earlier run');
  pending([p('old', 'runtime.create'), p('m1', 'runtime.followUp')]);
  assert.equal(n, 0, 'a follow-up');
  pending([p('m2', 'runtime.create')]);
  pending([]);
  pending([p('m2', 'runtime.create')]);
  assert.equal(n, 1, 'each send once');
  stop();
});
