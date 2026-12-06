// R2-18: a running turn's counter ticks in seconds; it read "11ms" and "567ms" in its first second.
import { expect, test } from 'vitest';
import { duration, ticking } from '../src/frame/rows-view.ts';

test('the_running_counter_says_seconds_from_its_first_tick', () => {
  expect(ticking(0)).toBe('0s');
  expect(ticking(11)).toBe('0s');
  expect(ticking(999)).toBe('0s');
  expect(ticking(1000)).toBe('1s');
  expect(ticking(1999), 'never rounded up ahead of the clock').toBe('1s');
  expect(ticking(64_500)).toBe('1m 4s');
  expect(duration(567), 'a finished turn keeps its precision').toBe('567ms');
});
