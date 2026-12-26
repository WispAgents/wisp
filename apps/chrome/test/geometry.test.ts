import { describe, expect, it } from 'vitest';
import { around, composerAt, coversAny, cropBox, dragBox, menuAt, sizeLabel, thumb } from '../src/geometry.ts';

describe('the picker geometry', () => {
  it('crops a CSS box at the screen scale, inside the capture', () => {
    expect(cropBox([10, 20, 100, 50], 2, 2560, 1600)).toEqual([20, 40, 200, 100]);
    // past the right and bottom edges: cut to what was captured, never 0 wide
    expect(cropBox([1270, 790, 100, 100], 2, 2560, 1600)).toEqual([2540, 1580, 20, 20]);
    expect(cropBox([-5, -5, 0, 0], 0, 100, 100)).toEqual([0, 0, 1, 1]);
  });

  it('boxes several picks and a drag either way', () => {
    expect(around([])).toBeUndefined();
    expect(around([[10, 10, 10, 10], [50, 0, 10, 40]])).toEqual([10, 0, 50, 40]);
    expect(dragBox(100, 80, 20, 10)).toEqual([20, 10, 80, 70]);
    expect(sizeLabel(362.4, 219.6)).toBe('362×220');
  });

  it('puts the composer under the picks, else above, else at the bottom, always on screen', () => {
    // room below
    expect(composerAt([100, 100, 200, 100], 560, 200, 1280, 800)).toEqual([100, 212]);
    // no room below: above
    expect(composerAt([100, 500, 200, 250], 560, 200, 1280, 800)).toEqual([100, 288]);
    // a pick that fills the screen: at the bottom, over it
    expect(composerAt([0, 0, 1280, 800], 560, 200, 1280, 800)).toEqual([12, 588]);
    // near the right edge: pulled in
    expect(composerAt([1200, 100, 40, 40], 560, 200, 1280, 800)[0]).toBe(1280 - 560 - 12);
    // the whole page: the bottom centre
    expect(composerAt(undefined, 560, 200, 1280, 800)).toEqual([360, 552]);
  });

  it('opens a list under the box, else over it, and never over the words while there’s room', () => {
    // the box is from 200 to 380
    expect(menuAt(120, 200, 380, 320, 180, 1280, 800)).toEqual({ x: 120, y: 386, w: 320, h: 180 });
    // no room under it: over it
    expect(menuAt(120, 500, 680, 320, 180, 1280, 800)).toEqual({ x: 120, y: 314, w: 320, h: 180 });
    // neither holds all of it: the roomier one, and it scrolls
    expect(menuAt(120, 200, 380, 560, 500, 1280, 800)).toEqual({ x: 120, y: 386, w: 560, h: 402 });
    // a window at 200%: too low for either, so it covers the box, whole and on screen
    expect(menuAt(120, 150, 330, 560, 360, 640, 400)).toEqual({ x: 68, y: 28, w: 560, h: 360 });
    // near the right edge, and wider than the window
    expect(menuAt(1200, 200, 380, 320, 180, 1280, 800).x).toBe(948);
    expect(menuAt(20, 200, 300, 560, 100, 360, 640)).toEqual({ x: 12, y: 306, w: 336, h: 100 });
  });
});

describe('the composer and the screenshot', () => {
  it('stays out of a pick it fits beside, and stands over one that fills the window', () => {
    expect(coversAny([0, 0, 1200, 42], [[0, 0, 1200, 42]], 1200, 800)).toBe(false);
    expect(coversAny([0, 0, 1200, 800], [[0, 0, 1200, 800]], 1200, 800)).toBe(true);
  });
  it('gives a thumbnail the shape of its pick, and says when it is cut', () => {
    expect(thumb([0, 0, 1200, 42])).toEqual({ w: 96, cut: true });
    expect(thumb([0, 0, 80, 40])).toEqual({ w: 64, cut: false });
    expect(thumb([0, 0, 10, 400])).toEqual({ w: 32, cut: false });
  });
});
