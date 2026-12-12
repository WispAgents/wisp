// A row dragged out of the window (ADR-0211): only a drag that ends past the window's edge, with nothing taking it,
// is "out"; a drop inside (a reorder, or nowhere) never is.
import { describe, expect, test, vi } from 'vitest';
import { endedOutside, reorderable, withDragOut } from '../src/pure.ts';

const win = { innerWidth: 1200, innerHeight: 800, screenX: 100, screenY: 50, outerWidth: 1200, outerHeight: 860 };
const end = (x: number, y: number, sx: number, sy: number, dropEffect = 'none') => ({ clientX: x, clientY: y, screenX: sx, screenY: sy, dropEffect });

describe('where a drag ended', () => {
  test('past any edge of the page, nothing taking it: out (Chrome, WebKit)', () => {
    expect(endedOutside(end(-40, 300, 60, 400), win, true)).toBe(true);
    expect(endedOutside(end(1300, 300, 1400, 400), win, false)).toBe(true);
    expect(endedOutside(end(500, -5, 600, 45), win, false)).toBe(true);
    expect(endedOutside(end(500, 900, 600, 990), win, false)).toBe(true);
  });
  test('inside the window it never is: a reorder in the list, or a drop on nothing', () => {
    expect(endedOutside(end(200, 300, 300, 400, 'move'), win, false)).toBe(false);
    expect(endedOutside(end(200, 300, 300, 400), win, false)).toBe(false);
    expect(endedOutside(end(200, 300, 300, 400), win, true)).toBe(false);
  });
  test('something outside took it (another app accepted the drop): not ours to open', () => {
    expect(endedOutside(end(-40, 300, 60, 400, 'copy'), win, true)).toBe(false);
  });
  test('Firefox (0,0 page point): the screen point decides, once the drag left the page', () => {
    expect(endedOutside(end(0, 0, 2000, 400), win, true)).toBe(true);
    expect(endedOutside(end(0, 0, 2000, 400), win, false)).toBe(false);
    expect(endedOutside(end(0, 0, 400, 300), win, true)).toBe(false);
  });
});

describe('a row that drags out', () => {
  const ev = (x: number, y: number, dropEffect: string) => ({ clientX: x, clientY: y, screenX: x, screenY: y, currentTarget: null, dataTransfer: { dropEffect, setData: vi.fn(), setDragImage: vi.fn(), types: [] } }) as unknown as DragEvent;
  test('a row that reorders keeps its reorder, and opens only when dropped outside', () => {
    const on = vi.fn();
    const out = vi.fn();
    const a = withDragOut(reorderable('l', 'a', () => ['a', 'b'], on), out);
    expect(a.draggable).toBe(true);
    expect(a.onDrop).toBeDefined();
    a.onDragStart?.(ev(10, 10, 'none'));
    a.onDragEnd?.(ev(10, 10, 'move'));
    expect(out).not.toHaveBeenCalled();
    a.onDragStart?.(ev(10, 10, 'none'));
    a.onDragEnd?.(ev(-50, 10, 'none'));
    expect(out).toHaveBeenCalledOnce();
  });
  test('a row with no reorder (Done) becomes draggable for this alone', () => {
    const out = vi.fn();
    const a = withDragOut(undefined, out);
    expect(a.draggable).toBe(true);
    expect(a.onDrop).toBeUndefined();
    a.onDragStart?.(ev(10, 10, 'none'));
    a.onDragEnd?.(ev(10, 5000, 'none'));
    expect(out).toHaveBeenCalledOnce();
  });
});
