// Owner's desktop test 2026-11-17 #18: the task list and the side panel couldn't be resized. Their widths, as v1
// clamped them (split.js clampW, panel.js paintWidth).
import { expect, test } from 'vitest';
import { besideTask, foldBeside, listDrag, listShown, listWidth, panelWidth } from '../src/frame/pane-widths.ts';

test('the list is 220 to 720 wide, and leaves the task 420 beside it (never under 260)', () => {
  expect(listWidth(100, 1600, 64)).toBe(220);
  expect(listWidth(500, 1600, 64)).toBe(500);
  expect(listWidth(900, 1600, 64)).toBe(720);
  expect(listWidth(700, 1000, 64)).toBe(516);
  expect(listWidth(700, 600, 0)).toBe(260);
});

test('the panel is at least 360, and the task beside it keeps 480', () => {
  expect(panelWidth(200, 1600, 404)).toBe(360);
  expect(panelWidth(600, 1600, 404)).toBe(600);
  expect(panelWidth(1200, 1600, 404)).toBe(716);
  // the list hidden: the panel may take what it left
  expect(panelWidth(1200, 1600, 0)).toBe(1120);
  expect(panelWidth(900, 900, 404)).toBe(360);
  // a very wide window: never past what the setting keeps (shell.panel.width's max), or the save is refused
  expect(panelWidth(2400, 3000, 0)).toBe(1600);
});

// QA round 2 desktop #1: at 900 and 1024 the list (~400) and the panel (360+) left the transcript 100–230 px, a word
// per line. v1 panel.js PANEL_WIDE: narrower than 1180 the panel takes the list's place while it's open.
test('under 1180 the open panel takes the list s place, and the task keeps 480 beside it', () => {
  expect(listShown(true, false, 900)).toBe(true);
  expect(listShown(true, true, 900)).toBe(false);
  expect(listShown(true, true, 1179)).toBe(false);
  expect(listShown(true, true, 1180)).toBe(true);
  expect(listShown(false, false, 1600)).toBe(false);
  // the room it leaves: at 900 the panel may take 420, the task keeps 480
  expect(900 - panelWidth(600, 900, 0)).toBeGreaterThanOrEqual(480);
  expect(panelWidth(480, 1024, 0)).toBe(480);
});

// QA round 3 desktop #2: with the side panel open the list could be dragged to 720 px, the transcript dropping to
// 136–296 px and the panel squeezed to its minimum. Opening the panel, it takes what the list leaves (v1: the panel
// gives way), never so little the task is under 480; dragging the list, it stops where the panel as it is and the
// task's 480 begin.
test('with the panel open the task keeps 480, and dragging the list never squeezes the panel', () => {
  // 1280, the list at 340: the panel gets 396 (v1), the task 480
  expect(besideTask({ win: 1280, rail: 64, list: 340, panel: 480, sideOpen: true })).toEqual({ list: 340, panel: 396 });
  // a list kept at 720 (dragged with the panel closed): the panel at its 360, the list what's left after the task's 480
  expect(besideTask({ win: 1440, rail: 64, list: 720, panel: 480, sideOpen: true })).toEqual({ list: 536, panel: 360 });
  // dragging the list with the panel at 480 (1440): it stops at 1440 - 64 - 480 - 480 = 416
  expect(listDrag({ win: 1440, rail: 64, want: 720, panel: 480 })).toBe(416);
  expect(listDrag({ win: 1440, rail: 64, want: 300, panel: 480 })).toBe(300);
  // never under its 220
  expect(listDrag({ win: 1180, rail: 64, want: 100, panel: 416 })).toBe(220);
  // the panel closed: the list as before (220–720, the task 420 beside it)
  expect(besideTask({ win: 1440, rail: 64, list: 720, panel: 480, sideOpen: false }).list).toBe(720);
});

// design/mobile.md §A.3: a foldable's hinge is never under a pane's edge
test('a foldable held open: the list ends at its vertical hinge and the task starts past it', () => {
  // 884 x 700, the hinge 20 px wide at 442, the rail 80 wide: the list fills the first screen past the rail
  expect(foldBeside({ hinge: { x: 442, y: 0, width: 20, height: 700 }, left: 80, win: 884 })).toEqual({ list: 362, gap: 20 });
  // a seamless fold (no gap): the edge is still the fold
  expect(foldBeside({ hinge: { x: 420, y: 0, width: 0, height: 840 }, left: 80, win: 840 })).toEqual({ list: 340, gap: 0 });
});

test('no fold layout on a flat screen, a stacked (tabletop) hinge, or a screen too narrow for its pane', () => {
  expect(foldBeside({ hinge: undefined, left: 80, win: 884 })).toBeUndefined();
  expect(foldBeside({ hinge: { x: 0, y: 350, width: 884, height: 20 }, left: 80, win: 884 })).toBeUndefined();
  // the list's screen past the rail is under 220
  expect(foldBeside({ hinge: { x: 280, y: 0, width: 0, height: 700 }, left: 80, win: 884 })).toBeUndefined();
  // the task's screen is under 320
  expect(foldBeside({ hinge: { x: 600, y: 0, width: 0, height: 700 }, left: 80, win: 884 })).toBeUndefined();
});
