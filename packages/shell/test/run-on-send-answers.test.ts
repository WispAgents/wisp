// R1-01 (phone QA 2026-12-05): Send on New task with a project from another computer cloned it there first (5–8 s on a
// cloud box) with nothing on screen, then jumped into the task from wherever you'd gone. Send answers in its frame now
// (New task closes, a loading toast for the whole setup), and the task opens by itself only if you stayed put.
import { expect, test } from 'vitest';
import { stillAt } from '../src/frame/run-on.ts';
import home from '../src/frame/HomeView.tsx?raw';

test('a_task_set_up_elsewhere_opens_by_itself_only_if_you_stayed_where_send_left_you', () => {
  expect(stillAt({ kind: 'home' }, { kind: 'home' })).toBe(true);
  expect(stillAt({ kind: 'home' }, { kind: 'view', id: 'phone.computers', params: null } as { kind: string })).toBe(false);
  expect(stillAt({ kind: 'home' }, { kind: 'task', id: 'p/other' } as { kind: string })).toBe(false);
});

test('send_with_a_checkout_answers_at_once_and_never_jumps_later', () => {
  const go = home.slice(home.indexOf('const go = (attachments'));
  const placed = go.indexOf('placeOn({');
  // the loading toast and New task's close come before the checkout, not after it
  expect(go.indexOf("tone: 'loading'")).toBeGreaterThan(-1);
  expect(go.indexOf("tone: 'loading'")).toBeLessThan(placed);
  expect(go.indexOf('props.onBack?.()')).toBeLessThan(placed);
  // when it starts: opened only if still there, else offered with Open; the pending toast goes either way
  expect(go).toMatch(/start\(attachments, cwd, stillAt\(left, /);
  expect(go.match(/shell\.toast\.dismiss\(pending\)/g)?.length).toBe(2);
  expect(home).toMatch(/action: \{ label: t\('shell\.runOn\.open'\)/);
});
