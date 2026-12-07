// A tablet's New task is a dialog over the list (design/mobile.md §A.2, owner 2026-12-06): a tap on its scrim (the
// frame itself, under the dialog) closes it, the draft kept as its × does; a tap inside the dialog, or on the frame
// when nothing is over the list, does nothing.
import { expect, test } from 'vitest';
import { createSignal } from 'solid-js';
import { mount } from './helpers.tsx';
import { Frame } from '../src/index.ts';

test('tablet_new_task_dialog_closes_on_a_tap_outside_only', () => {
  let closed = 0;
  const [behind, setBehind] = createSignal(true);
  const root = mount(() => (
    <Frame layout="stack" page="main" behind={behind()} onBehindDismiss={() => void closed++} top={<span />} list={<span />} main={<button type="button" data-test="inside">x</button>} />
  ));
  const frame = root.querySelector<HTMLElement>('[data-kit="frame"]');
  const inside = root.querySelector<HTMLElement>('[data-test="inside"]');
  if (!frame || !inside) throw new Error('frame not drawn');
  inside.click();
  expect(closed).toBe(0);
  frame.click();
  expect(closed).toBe(1);
  // nothing over the list (a task's page): the frame's own tap means nothing
  setBehind(false);
  frame.click();
  expect(closed).toBe(1);
});
