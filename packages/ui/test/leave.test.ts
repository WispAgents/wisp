// ADR-0165: an overlay in the phone apps leaves as it came. The kit lays an inert copy where it was for the look's exit
// animation, only while motion is on, and never in the browser.
import { afterEach, expect, test, vi } from 'vitest';
import { createRoot, createSignal } from 'solid-js';
import { leave, leavesOnClose } from '../src/motion/leave.ts';
import { setMotion } from '../src/motion/page-motion.ts';

const surface = (): HTMLElement => {
  const el = document.createElement('div');
  el.id = 'sheet-1';
  el.setAttribute('data-kit', 'sheet');
  el.innerHTML = '<button id="close-1">x</button>';
  // the look's exit (the motion sheet isn't parsed here): an animation the copy would play
  el.style.setProperty('animation-name', 'k-android-sheet-out');
  el.getBoundingClientRect = () => ({ left: 10, top: 400, width: 380, height: 300, right: 390, bottom: 700, x: 10, y: 400, toJSON: () => ({}) });
  document.body.append(el);
  return el;
};
const copies = (): HTMLElement[] => [...document.querySelectorAll<HTMLElement>('[data-leaving]')];

afterEach(async () => {
  await setMotion(false);
  document.body.innerHTML = '';
  document.documentElement.removeAttribute('data-platform');
  vi.useRealTimers();
});

test('nothing_is_copied_while_motion_is_off_or_in_the_browser', async () => {
  document.documentElement.setAttribute('data-platform', 'android');
  leave(surface(), 'sheet');
  expect(copies()).toHaveLength(0);
  await setMotion(true);
  document.documentElement.removeAttribute('data-platform');
  leave(surface(), 'sheet');
  expect(copies()).toHaveLength(0);
});

test('a_copy_sits_where_the_overlay_was_inert_without_ids_and_goes_when_its_animation_ends', async () => {
  document.documentElement.setAttribute('data-platform', 'android');
  await setMotion(true);
  vi.useFakeTimers();
  const el = surface();
  leave(el, 'sheet');
  const [ghost] = copies();
  expect(ghost?.getAttribute('data-leaving')).toBe('sheet');
  expect(ghost?.getAttribute('aria-hidden')).toBe('true');
  expect(ghost?.inert).toBe(true);
  expect(ghost?.querySelector('[id]')).toBeNull();
  expect(ghost?.id).toBe('');
  expect(ghost?.style.getPropertyValue('--k-leave-y')).toBe('400px');
  expect(ghost?.style.getPropertyValue('--k-leave-w')).toBe('380px');
  ghost?.dispatchEvent(new Event('animationend'));
  expect(copies()).toHaveLength(0);
  // one whose animation never ends (a tab in the background) goes anyway
  leave(el, 'sheet');
  expect(copies()).toHaveLength(1);
  vi.advanceTimersByTime(800);
  expect(copies()).toHaveLength(0);
});

test('a_mounted_overlay_leaves_once_as_open_turns_false', async () => {
  document.documentElement.setAttribute('data-platform', 'ios');
  await setMotion(true);
  const el = surface();
  const [open, setOpen] = createSignal(false);
  const stop = createRoot((dispose) => {
    leavesOnClose(open, () => el, 'menu');
    return dispose;
  });
  setOpen(true);
  expect(copies()).toHaveLength(0);
  setOpen(false);
  expect(copies().map((g) => g.getAttribute('data-leaving'))).toEqual(['menu']);
  stop();
});

test('a_scrims_copy_sits_under_the_surfaces_whichever_leaves_first', async () => {
  document.documentElement.setAttribute('data-platform', 'android');
  await setMotion(true);
  const card = surface();
  card.setAttribute('data-kit', 'dialog');
  const scrim = surface();
  scrim.setAttribute('data-kit', 'backdrop');
  leave(card, 'dialog');
  leave(scrim, 'backdrop');
  expect(copies().map((g) => g.getAttribute('data-leaving'))).toEqual(['backdrop', 'dialog']);
});

test('a_dialog_the_look_draws_as_a_sheet_leaves_as_a_sheet', async () => {
  document.documentElement.setAttribute('data-platform', 'ios');
  await setMotion(true);
  const card = surface();
  card.setAttribute('data-kit', 'sheet');
  leave(card, 'dialog');
  expect(copies().map((g) => g.getAttribute('data-leaving'))).toEqual(['sheet']);
});
