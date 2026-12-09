// How a phone's list flings (R4-01), in VirtualList's phone half (virtual-phone.ts): the browser's list never fetches it
// and draws as before.
// A fast fling on the emulator's ~325 tasks left the list blank for ~1.4 s: each fling frame built three viewports of
// rows at once (300–500 ms long tasks), and the anchor row's correction read the layout right after a re-plan drew rows
// (0.7–1.2 s of forced layouts) while the compositor scrolled on into nothing.
import type { Range } from './virtual-math.ts';

/** How many rows `next` draws that `shown` doesn't (R4-01: a frame that would build more than a viewport's draws the
 *  rows in view first). */
export function freshRows(shown: Pick<Range, 'start' | 'end'>, next: Pick<Range, 'start' | 'end'>): number {
  const overlap = Math.max(0, Math.min(shown.end, next.end) - Math.max(shown.start, next.start));
  return Math.max(0, next.end - next.start - overlap);
}


/** One list's fling state (`{}` at first): the window last drawn, and whether it moves and what its anchor moved
 *  meanwhile. */
export interface Fling {
  shown?: Range;
  gen?: number;
  release?: boolean;
  on?: boolean;
  scrolled?: boolean;
  shift?: number;
}

/**
 * The rows a frame draws: a frame a fling jumps far in (more new rows than are in view) draws the rows in view only
 * (`inViewOf`, no overscan),
 * and the rows it leads by two frames later if it hasn't jumped again (`again` re-plans then).
 */
export function plan(f: Fling, full: Range, inViewOf: () => Range, again: () => void): Range {
  const was = f.shown;
  if (f.release || !was) {
    f.release = false;
    return (f.shown = full);
  }
  const inView = inViewOf();
  if (freshRows(was, full) <= inView.end - inView.start) return (f.shown = full);
  const gen = (f.gen = (f.gen ?? 0) + 1);
  requestAnimationFrame(() =>
    requestAnimationFrame(() => {
      if (gen !== f.gen) return;
      f.release = true;
      again();
    }),
  );
  return (f.shown = inView);
}

/**
 * A scroll event: the list moves (until a frame comes with none: a fling scrolls every frame, however long the main
 * thread's tasks), and what its anchor row moved since is applied now, on the layout the frame starts with, before the
 * rows it brings are drawn. Returns the scrollTop. `rest(shift)`: the first frame at rest takes what's left.
 */
export function scrolled(f: Fling, el: HTMLElement, rest: (shift: number) => void): number {
  if (!f.on) {
    f.on = true;
    const watch = (): void => {
      // scroll events come before the frame's animation callbacks: a frame without one is the list at rest
      if (f.scrolled) {
        f.scrolled = false;
        return void requestAnimationFrame(watch);
      }
      f.on = false;
      const shift = f.shift ?? 0;
      f.shift = 0;
      if (shift) rest(shift);
    };
    requestAnimationFrame(watch);
  }
  f.scrolled = true;
  const top = el.scrollTop;
  if (!f.shift) return top;
  const next = Math.max(0, top + f.shift);
  el.scrollTop = next;
  f.shift = 0;
  return next;
}

/** Whether the anchor's move waits for the next scroll event (the list moves): read now, after the rows a re-plan drew,
 *  the scrollTop forced their layout. */
export function defer(f: Fling, moved: number): boolean {
  if (!f.on) return false;
  f.shift = (f.shift ?? 0) + moved;
  return true;
}
