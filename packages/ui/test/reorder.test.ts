// v1 #772: items of one list dragged (or moved with Alt+arrows) into your own order; a drop from another list is ignored.
import { expect, test } from 'vitest';
import { reorderable, reordered } from '../src/core/reorder.ts';

const ev = <T extends object>(o: T): T & { preventDefault: () => void; currentTarget: HTMLElement } => ({ preventDefault: () => undefined, currentTarget: document.createElement('button'), ...o });
/** one drag's DataTransfer, shared by its start and its drop, as a browser's is */
const transfer = () => {
  const data = new Map<string, string>();
  return {
    setData: (t: string, v: string) => void data.set(t, v),
    getData: (t: string) => data.get(t) ?? '',
    get types() {
      return [...data.keys()];
    },
    effectAllowed: 'all',
  };
};

test('a_dragged_or_alt_moved_item_lands_before_the_one_it_was_dropped_on_and_only_within_its_list', () => {
  expect(reordered(['a', 'b', 'c'], 'c', 'a')).toEqual(['c', 'a', 'b']);
  expect(reordered(['a', 'b', 'c'], 'a', undefined)).toEqual(['b', 'c', 'a']);
  const ids = (): string[] => ['a', 'b', 'c'];
  const got: [string, string | undefined][] = [];
  const on = (id: string, before: string | undefined): void => void got.push([id, before]);
  expect(reorderable('l', 'a', ids, undefined)).toEqual({});
  const a = reorderable('l', 'a', ids, on);
  const c = reorderable('l', 'c', ids, on);
  const other = reorderable('m', 'x', () => ['x'], on);
  const one = transfer();
  a.onDragStart?.(ev({ dataTransfer: one }) as unknown as DragEvent);
  c.onDrop?.(ev({ dataTransfer: one }) as unknown as DragEvent);
  const two = transfer();
  other.onDragStart?.(ev({ dataTransfer: two }) as unknown as DragEvent);
  a.onDrop?.(ev({ dataTransfer: two }) as unknown as DragEvent);
  // keyboard: Alt+→ moves it one place on, Alt+← one back; at the end nothing happens
  a.onKeyDown?.(ev({ altKey: true, key: 'ArrowRight' }) as unknown as KeyboardEvent);
  c.onKeyDown?.(ev({ altKey: true, key: 'ArrowLeft' }) as unknown as KeyboardEvent);
  c.onKeyDown?.(ev({ altKey: true, key: 'ArrowRight' }) as unknown as KeyboardEvent);
  a.onKeyDown?.(ev({ altKey: false, key: 'ArrowRight' }) as unknown as KeyboardEvent);
  expect(got).toEqual([
    ['a', 'c'],
    ['a', 'c'],
    ['c', 'b'],
  ]);
});

test('a_drag_shows_no_preview_box_and_dims_its_item_until_it_ends', () => {
  const a = reorderable('l', 'a', () => ['a', 'b'], () => undefined);
  const el = document.createElement('div');
  const images: unknown[] = [];
  const dt = { ...transfer(), setDragImage: (img: unknown) => void images.push(img) };
  a.onDragStart?.({ dataTransfer: dt, currentTarget: el } as unknown as DragEvent);
  expect(images).toHaveLength(1);
  expect((images[0] as HTMLImageElement).src).toMatch(/^data:image\/gif/);
  expect(el.hasAttribute('data-dragging')).toBe(true);
  a.onDragEnd?.({ currentTarget: el } as unknown as DragEvent);
  expect(el.hasAttribute('data-dragging')).toBe(false);
});

test('dropped_on_the_lower_half_of_the_last_row_the_first_of_two_goes_last', () => {
  const got: [string, string | undefined][] = [];
  const on = (id: string, before: string | undefined): void => void got.push([id, before]);
  const ids = (): string[] => ['a', 'b'];
  // two rows stacked: a at y 0–40, b at y 40–80
  const list = document.createElement('div');
  const rowA = document.createElement('div');
  const rowB = document.createElement('div');
  list.append(rowA, rowB);
  const box = (top: number) => ({ top, left: 0, width: 200, height: 40, right: 200, bottom: top + 40 }) as DOMRect;
  rowA.getBoundingClientRect = () => box(0);
  rowB.getBoundingClientRect = () => box(40);
  const a = reorderable('l', 'a', ids, on);
  const b = reorderable('l', 'b', ids, on);
  const drop = (target: typeof b, el: HTMLElement, y: number): void => {
    const dt = transfer();
    a.onDragStart?.({ dataTransfer: dt, currentTarget: rowA } as unknown as DragEvent);
    target.onDragOver?.({ dataTransfer: dt, currentTarget: el, clientX: 10, clientY: y, preventDefault: () => undefined } as unknown as DragEvent);
    expect(el.dataset['dropOn']).toBe(y - el.getBoundingClientRect().top > 20 ? 'after' : 'before');
    target.onDrop?.({ dataTransfer: dt, currentTarget: el, clientX: 10, clientY: y, preventDefault: () => undefined } as unknown as DragEvent);
  };
  drop(b, rowB, 75); // b's lower half: a goes to the end
  drop(b, rowB, 45); // b's upper half: before b, where it already is
  expect(got).toEqual([
    ['a', undefined],
    ['a', 'b'],
  ]);
  // chips on one line split left/right instead
  const c1 = document.createElement('span');
  const c2 = document.createElement('span');
  list.replaceChildren(c1, c2);
  c1.getBoundingClientRect = () => ({ top: 0, left: 0, width: 60, height: 20 }) as DOMRect;
  c2.getBoundingClientRect = () => ({ top: 0, left: 60, width: 60, height: 20 }) as DOMRect;
  got.length = 0;
  const dt = transfer();
  a.onDragStart?.({ dataTransfer: dt, currentTarget: c1 } as unknown as DragEvent);
  b.onDrop?.({ dataTransfer: dt, currentTarget: c2, clientX: 110, clientY: 5, preventDefault: () => undefined } as unknown as DragEvent);
  expect(got).toEqual([['a', undefined]]);
});
