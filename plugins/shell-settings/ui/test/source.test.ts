import { expect, test } from 'vitest';
import type { Json } from '@wisp/client';
import { BOOL_KEYS, inverted, onOff } from '../src/source.ts';

test('a_switch_on_a_bool_setting_writes_true_or_false_not_v1s_on_and_off', () => {
  const wrote: Json[] = [];
  const row = (v: Json) => ({ value: () => v, set: (x: Json) => void wrote.push(x) });
  // channels.acceptChannels is `bool` in its manifest: 'on' was refused ("must be true or false")
  onOff(row(null), false, 'channels.acceptChannels').set(true);
  onOff(row(true), false, 'channels.acceptChannels').set(false);
  // a v1-style word setting keeps its words
  onOff(row('off'), true, 'settings.notify').set(true);
  expect(wrote).toEqual([true, false, 'on']);
  expect((onOff(row('on'), false).value as () => boolean)()).toBe(true);
  expect((onOff(row(true), false).value as () => boolean)()).toBe(true);
  expect([...BOOL_KEYS].sort()).toEqual(['channels.acceptChannels', 'crew.tint', 'runtime.apps', 'runtime.blocks', 'runtime.contextPeek', 'runtime.followUpJoins', 'runtime.keepRunning', 'runtime.nameTasks', 'runtime.rewind', 'runtime.taskMessages', 'runtime.watch', 'settings.chatThinking', 'ship.fixConflicts', 'worktrees.makeAhead']);
});

test('wisp blocks off writes the false the runtime reads as plain markdown answers; unset is on_v1_blocks_switch', () => {
  const wrote: Json[] = [];
  const row = (v: Json) => ({ value: () => v, set: (x: Json) => void wrote.push(x) });
  // General's wisp blocks row: on by default (runtime on_unless_off), off sends --plain to the harness (runtime lifecycle test)
  expect((onOff(row(null), true, 'runtime.blocks').value as () => boolean)()).toBe(true);
  onOff(row(null), true, 'runtime.blocks').set(false);
  expect(wrote).toEqual([false]);
  expect((onOff(row(false), true, 'runtime.blocks').value as () => boolean)()).toBe(false);
});

test('Ledger mode is settings.transcript inverted: off when unset (Chat by default), on writes off, off writes on', () => {
  const wrote: Json[] = [];
  const row = (v: Json) => ({ value: () => v, set: (x: Json) => void wrote.push(x) });
  const ledger = (v: Json) => inverted(onOff(row(v), true, 'settings.transcript'));
  expect([null, 'on', 'off'].map((v) => (ledger(v).value as () => boolean)())).toEqual([false, false, true]);
  ledger(null).set(true);
  ledger('off').set(false);
  expect(wrote).toEqual(['off', 'on']);
});
