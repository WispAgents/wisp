// Two windows on one task's notes (ADR-0182): each sends what it changed, so changes to different notes made at once
// both stay (a whole list sent back put the other window's older copy over it: a sent note turned draft again).
import { expect, test } from 'vitest';
import { apply, prune } from '../src/pins.ts';
import type { Pin } from '../src/model.ts';

const pin = (n: number, o: Partial<Pin> = {}): Pin => ({ id: `p${n}`, n, kind: 'element', page: '/', rect: { x: 0, y: 0, w: 10, h: 10 }, note: '', state: 'draft', at: 1000, ...o });

test("another window's change keeps this one's: its pins set in place, new ones in number order, dropped ones gone", () => {
  // here: 1 and 2 marked sent; there, at the same time: 3 added, from the list before the send
  const here = [pin(1, { state: 'sent', turns: 4 }), pin(2, { state: 'sent', turns: 4 })];
  expect(apply(here, [pin(3)], new Set())).toEqual([...here, pin(3)]);
  // there: 2's words changed, 1 dropped
  expect(apply(here, [pin(2, { state: 'sent', turns: 4, note: 'Bigger' })], new Set(['p1']))).toEqual([pin(2, { state: 'sent', turns: 4, note: 'Bigger' })]);
  // a note dropped there and set in the same change stays dropped
  expect(apply(here, [pin(5)], new Set(['p5']))).toEqual(here);
});

test('a task whose newest note is a month old goes; a quiet store stays the same object (nothing saved)', () => {
  const day = 24 * 3600 * 1000;
  const now = 100 * day;
  const all = { a: [pin(1, { at: now - 40 * day }), pin(2, { at: now - 2 * day })], b: [pin(1, { at: now - 31 * day })] };
  expect(Object.keys(prune(all, now))).toEqual(['a']);
  const fresh = { a: all.a };
  expect(prune(fresh, now)).toBe(fresh);
});
