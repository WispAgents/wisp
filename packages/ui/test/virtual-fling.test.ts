// R4-01: a phone's fling (~325 tasks on the emulator) left the list blank ~1.4 s: each frame built three viewports of
// rows at once, and the anchor's correction read the layout right after a re-plan drew rows. virtual-phone.ts: a frame
// that jumps far draws the rows in view first; a correction while the list moves waits for its next scroll event.
import { expect, test } from 'vitest';
import { computeRange, offsets } from '../src/layout/virtual-math.ts';
import { defer, plan, scrolled, type Fling } from '../src/layout/virtual-fling.ts';

const view = (top: number) => () => computeRange(offs, top, 760, 0);

const offs = offsets(Array.from({ length: 300 }, () => 76));
const frame = (): Promise<void> => new Promise((r) => requestAnimationFrame(() => r()));

test('a_frame_a_fling_jumps_far_in_draws_the_rows_in_view_then_the_rows_ahead', async () => {
  const f: Fling = {};
  let again = 0;
  const first = computeRange(offs, 0, 760, 6);
  expect(plan(f, first, view(0), () => again++), 'the first window as it is').toEqual(first);
  // a small step: drawn whole
  const step = computeRange(offs, 152, 760 + 600, 6);
  expect(plan(f, step, view(152), () => again++)).toEqual(step);
  // a jump 5,000 px on, with two viewports of lead: the rows in view only
  const jump = computeRange(offs, 5000, 760 * 3, 6);
  const drawn = plan(f, jump, view(5000), () => again++);
  expect(drawn).toEqual(computeRange(offs, 5000, 760, 0));
  expect(drawn.end - drawn.start).toBeLessThan(jump.end - jump.start);
  expect(drawn.padTop + (drawn.end - drawn.start) * 76 + drawn.padBottom, 'the spacers keep the height').toBe(offs[300]);
  await frame();
  await frame();
  expect(again, 'asks for the rest two frames later').toBe(1);
  expect(plan(f, jump, view(5000), () => again++), 'then draws the lead').toEqual(jump);
});

test('a_newer_jump_cancels_the_rest_an_older_one_asked_for', async () => {
  const f: Fling = {};
  let again = 0;
  plan(f, computeRange(offs, 0, 760, 6), view(0), () => again++);
  plan(f, computeRange(offs, 5000, 2280, 6), view(5000), () => again++);
  plan(f, computeRange(offs, 12000, 2280, 6), view(12000), () => again++);
  await frame();
  await frame();
  expect(again).toBe(1);
});

test('a_correction_while_moving_waits_for_the_next_scroll_event_and_at_rest_is_applied_once', async () => {
  const f: Fling = {};
  const el = { scrollTop: 1000 } as HTMLElement;
  const rest: number[] = [];
  expect(defer(f, 12), 'at rest: applied at once by the caller').toBe(false);
  expect(scrolled(f, el, (s) => rest.push(s))).toBe(1000);
  expect(defer(f, 12), 'moving: put off').toBe(true);
  el.scrollTop = 1400; // the compositor scrolled on meanwhile
  expect(scrolled(f, el, (s) => rest.push(s)), 'the next scroll event applies it where the list is').toBe(1412);
  expect(defer(f, -4)).toBe(true);
  await frame(); // a frame with a scroll event: still moving
  await frame(); // none: at rest, what's left is applied
  expect(rest).toEqual([-4]);
  expect(defer(f, 3)).toBe(false);
});
