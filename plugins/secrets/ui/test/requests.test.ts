import { expect, test } from 'vitest';
import { ordered, splitTask, wispKeys } from '../src/pure.ts';
import { requestOf, type Request } from '../src/types.ts';
import { answerParams } from '../src/views.ts';

const r = (id: string, state: Request['state'], at: number): Request => ({ id, taskId: 't', name: id.toUpperCase(), reason: '', state, at });

test('waiting requests come first in the order asked, then the answered ones newest first', () => {
  const out = ordered([r('a', 'provided', 1), r('b', 'waiting', 5), r('c', 'declined', 3), r('d', 'waiting', 2)]);
  expect(out.map((x) => x.id)).toEqual(['d', 'b', 'c', 'a']);
});

test("a task's key splits into its peer and bare id; a bare id is this wisp's", () => {
  expect(splitTask('home', 'box:abc')).toEqual({ peer: 'box', task: 'abc' });
  expect(splitTask('home', 'abc')).toEqual({ peer: 'home', task: 'abc' });
});

test('a row reads as a request with no value field, and the dialog refuses params without an id', () => {
  const q = requestOf({ id: 'q', task_id: 't', name: 'N', reason: 'why', state: 'waiting', source: '', item: '', at: 1, answered_at: 0 });
  expect(Object.keys(q)).not.toContain('value');
  expect(q.taskId).toBe('t');
  expect(() => answerParams({ peer: 'p', name: 'N' })).toThrow();
  expect(answerParams({ peer: 'p', id: 'q', name: 'N' }).reason).toBe('');
});

test("wisp's own keys sum up by connector once each, machine keys and the rest", () => {
  const k = wispKeys(['connector:linear:oauth', 'connector:linear:refresh', 'connector:posthog:token', 'machines.33dbfa', 'machines.78b181', 'grid-client:x']);
  expect(k).toEqual({ connectors: ['Linear', 'Posthog'], machines: 2, other: 1 });
  expect(wispKeys([])).toEqual({ connectors: [], machines: 0, other: 0 });
});
