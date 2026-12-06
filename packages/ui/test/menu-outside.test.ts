// @vitest-environment happy-dom
// IOS-19: with the You menu open, a tap on a task row closed the menu and opened the task. A finger's tap outside a
// menu closes it and stops there; a mouse click outside goes on; a tap in the menu is the menu's.
import { expect, test, vi } from 'vitest';
import { tapOutsideCloses } from '../src/controls/menu-outside.ts';

const press = (el: Element, pointerType: string): boolean => {
  const down = new Event('pointerdown', { bubbles: true, cancelable: true });
  Object.defineProperty(down, 'pointerType', { value: pointerType });
  el.dispatchEvent(down);
  return el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
};

test('a_tap_outside_an_open_menu_closes_it_and_the_row_under_it_hears_nothing', () => {
  document.body.innerHTML = '<div id="row"></div><div data-scope="menu"><div id="item"></div></div>';
  const row = document.getElementById('row') as HTMLElement;
  const item = document.getElementById('item') as HTMLElement;
  const opened = vi.fn();
  row.addEventListener('click', opened);
  let open = true;
  const close = vi.fn(() => void (open = false));
  const stop = tapOutsideCloses({ open: () => open, close });
  expect(press(row, 'touch'), 'the click is cancelled').toBe(false);
  expect(close).toHaveBeenCalledTimes(1);
  expect(opened).not.toHaveBeenCalled();
  // closed: the next tap is the row's
  press(row, 'touch');
  expect(opened).toHaveBeenCalledTimes(1);
  // a tap on the menu's own row is the menu's
  open = true;
  const chose = vi.fn();
  item.addEventListener('click', chose);
  press(item, 'touch');
  expect(chose).toHaveBeenCalledTimes(1);
  expect(close).toHaveBeenCalledTimes(1);
  // a mouse click outside goes on (a desktop's menu)
  press(row, 'mouse');
  expect(opened).toHaveBeenCalledTimes(2);
  stop();
});
