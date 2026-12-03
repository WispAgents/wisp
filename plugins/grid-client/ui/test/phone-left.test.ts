// The one-time code's countdown (ADR-0161): minutes and zero-padded seconds, rounded up, never below 0:00.
import { expect, test } from 'vitest';
import { left } from '../src/panes/phone-left.ts';

test('what is left of a code reads m:ss, rounded up', () => {
  expect(left(120_000)).toBe('2:00');
  expect(left(102_001)).toBe('1:43');
  expect(left(9_000)).toBe('0:09');
  expect(left(1)).toBe('0:01');
  expect(left(-5_000)).toBe('0:00');
});
