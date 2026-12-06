// R2-17: after a fling on a phone the list's lower half was blank for a moment: a moving list draws ahead of where it
// goes, a few of its last steps (at most two viewports); at rest, the viewport alone.
import { expect, test } from 'vitest';
import { computeRange, leadWindow, LEAD_MAX_VIEWPORTS, LEAD_STEPS, offsets, rowEstimate } from '../src/layout/virtual-math.ts';
import { freshRows } from '../src/layout/virtual-fling.ts';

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

// R3-04: a fling's landing was planned with the fixed estimate (58 px for 76 px rows on a phone): every row it drew
// moved the rest, and the list re-planned over and over while the compositor scrolled on into blank space. A row not
// drawn yet counts as the mean of the rows drawn so far.
test('a_row_not_drawn_yet_counts_as_the_mean_of_the_rows_drawn_else_the_estimate', () => {
  expect(rowEstimate(undefined, 58)).toBe(58);
  expect(rowEstimate(76, 58)).toBe(76);
  expect(rowEstimate(75.6, 58), 'whole px').toBe(76);
  expect(rowEstimate(0, 58), 'nothing measured worth having').toBe(58);
  expect(rowEstimate(Number.NaN, 58)).toBe(58);
  // 600 rows of 76 px, 30 drawn: the landing row of a fling to 5757 px is the right one with the mean, 14 rows off without
  const drawn = (est: number) => offsets(Array.from({ length: 600 }, (_, i) => (i < 30 ? 76 : est)));
  const at = (offs: readonly number[]) => computeRange(offs, 5757, 650, 0).start;
  expect(at(drawn(rowEstimate(76, 58)))).toBe(Math.floor(5757 / 76));
  expect(at(drawn(58))).toBeGreaterThan(Math.floor(5757 / 76) + 10);
});

// R4-01: a phone's fling frame drew three viewports of new rows at once (300–500 ms long tasks on the emulator): a frame
// that would build more rows than are in view draws those in view first. freshRows counts what a frame would build.
test('fresh_rows_counts_the_rows_a_new_window_draws_that_the_shown_one_does_not', () => {
  expect(freshRows({ start: 0, end: 20 }, { start: 0, end: 20 }), 'the same window').toBe(0);
  expect(freshRows({ start: 0, end: 20 }, { start: 5, end: 25 }), 'a step down').toBe(5);
  expect(freshRows({ start: 10, end: 30 }, { start: 5, end: 25 }), 'a step up').toBe(5);
  expect(freshRows({ start: 0, end: 20 }, { start: 100, end: 160 }), 'a fling past what is drawn').toBe(60);
  expect(freshRows({ start: 0, end: 20 }, { start: 2, end: 10 }), 'a smaller window builds nothing').toBe(0);
});
