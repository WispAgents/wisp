// What waits on you in an open task (foot/model.ts): the live question and the queue, from the server's row.
import { expect, test } from 'vitest';
import { askOf, lastTurnOf, queueOf } from '../src/foot/model.ts';

test('a waiting question reads from the row with its choices; a tool approval says so; the queue keeps its order', () => {
  const row = (ask: unknown, queue: unknown[] = []) => ({ id: 's', body: { ext: { 'wisp.runtime': { ask } }, queue } });
  expect(askOf(row({ id: 'q1', question: 'Which db?', options: ['Postgres', { label: 'SQLite' }] }))).toEqual({ id: 'q1', question: 'Which db?', options: ['Postgres', 'SQLite'], approval: false });
  expect(askOf(row({ question: 'Run rm -rf build?', options: ['allow', 'always', 'deny'] }))?.approval).toBe(true);
  expect(askOf(row(null))).toBeUndefined();
  expect(askOf(undefined)).toBeUndefined();
  expect(queueOf(row(null, [{ id: 'u1', text: 'then a toggle', at: 1 }, { id: 'u2', text: 'and tests' }, { text: 'no id' }]))).toEqual([{ id: 'u1', text: 'then a toggle' }, { id: 'u2', text: 'and tests' }]);
});

// The live question goes in the feed under the task's last turn (a long one scrolls; pinned over the reply box it couldn't)
test('the question goes under the task s last turn: highest idx of its own turns, none before a first_last_turn_of', () => {
  const rows = [
    { id: 'p1:t1', body: { id: 't1', sessionId: 's', idx: 0 } },
    { id: 'p1:t3', body: { id: 't3', sessionId: 's', idx: 2 } },
    { id: 'p1:t2', body: { id: 't2', sessionId: 's', idx: 1 } },
    { id: 'p1:x9', body: { id: 'x9', sessionId: 'other', idx: 7 } },
    null,
  ];
  expect(lastTurnOf(rows, 's')).toBe('t3');
  expect(lastTurnOf(rows, 'p1:s')).toBe('t3');
  expect(lastTurnOf(rows, 'none')).toBeUndefined();
  expect(lastTurnOf([], 's')).toBeUndefined();
});
