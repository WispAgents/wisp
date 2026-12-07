// design/mobile.md §A.3: a foldable's hinge is never under a pane's edge. The phone frame ends the list's column at a
// vertical hinge (the Viewport Segments API) and starts the task past it.
import { expect, test } from 'vitest';
import { foldBeside, hingeOf } from '../src/shell/fold.ts';

test('a foldable held open: the list ends at its vertical hinge and the task starts past it', () => {
  // 884 x 700, the hinge 20 px wide at 442, the rail 80 wide: the list fills the first screen past the rail
  const hinge = hingeOf([{ x: 0, y: 0, width: 442, height: 700 }, { x: 462, y: 0, width: 422, height: 700 }]);
  expect(hinge).toEqual({ x: 442, y: 0, width: 20, height: 700 });
  expect(foldBeside({ hinge, left: 80, win: 884 })).toEqual({ list: 362, gap: 20 });
  // a seamless fold (no gap): the edge is still the fold
  expect(foldBeside({ hinge: { x: 420, y: 0, width: 0, height: 840 }, left: 80, win: 840 })).toEqual({ list: 340, gap: 0 });
});

test('no fold layout on a flat screen, a stacked (tabletop) hinge, or a screen too narrow for its pane', () => {
  expect(hingeOf(null)).toBeUndefined();
  expect(hingeOf([{ x: 0, y: 0, width: 884, height: 700 }])).toBeUndefined();
  expect(foldBeside({ hinge: undefined, left: 80, win: 884 })).toBeUndefined();
  const tabletop = hingeOf([{ x: 0, y: 0, width: 884, height: 340 }, { x: 0, y: 360, width: 884, height: 340 }]);
  expect(tabletop).toEqual({ x: 0, y: 340, width: 884, height: 20 });
  expect(foldBeside({ hinge: tabletop, left: 80, win: 884 })).toBeUndefined();
  // the list's screen past the rail is under 220; the task's screen is under 320
  expect(foldBeside({ hinge: { x: 280, y: 0, width: 0, height: 700 }, left: 80, win: 884 })).toBeUndefined();
  expect(foldBeside({ hinge: { x: 600, y: 0, width: 0, height: 700 }, left: 80, win: 884 })).toBeUndefined();
});
