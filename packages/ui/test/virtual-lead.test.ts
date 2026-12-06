// R2-17: after a fling on a phone the list's lower half was blank for a moment: a moving list draws ahead of where it
// goes, a few of its last steps (at most two viewports); at rest, the viewport alone.
import { expect, test } from 'vitest';
import { computeRange, leadWindow, LEAD_MAX_VIEWPORTS, LEAD_STEPS, offsets } from '../src/layout/virtual-math.ts';

test('a_moving_list_draws_ahead_in_the_direction_it_moves_and_at_rest_only_the_viewport', () => {
  expect(leadWindow(1000, 800, 0)).toEqual({ top: 1000, view: 800 });
  expect(leadWindow(1000, 800, 50)).toEqual({ top: 1000, view: 800 + 50 * LEAD_STEPS });
  expect(leadWindow(1000, 800, -50)).toEqual({ top: 1000 - 50 * LEAD_STEPS, view: 800 + 50 * LEAD_STEPS });
  expect(leadWindow(1000, 800, 5000), 'a fling is capped').toEqual({ top: 1000, view: 800 * (1 + LEAD_MAX_VIEWPORTS) });
  // 100 rows of 72 px: a fling down draws rows below the viewport the fixed overscan wouldn't
  const offs = offsets(Array.from({ length: 100 }, () => 72));
  const still = computeRange(offs, 1440, 720, 2);
  const w = leadWindow(1440, 720, 300);
  const moving = computeRange(offs, w.top, w.view, 2);
  expect(moving.start).toBe(still.start);
  expect(moving.end).toBeGreaterThan(still.end + 10);
  expect(moving.padTop + (moving.end - moving.start) * 72 + moving.padBottom).toBe(offs[100]);
});
