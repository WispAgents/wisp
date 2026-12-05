// ADR-0165: New task grows out of the FAB that was tapped and closes back into it, its leaving copy keeping the frame
// around it (so the look's rules still reach it); a picture zooms out of its thumbnail and back into the one it shows.
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { leave } from '../src/motion/leave.ts';
import { rememberOrigin, GROW_FROM } from '../src/motion/origin.ts';
import { setMotion } from '../src/motion/page-motion.ts';
import { zoomClose, zoomOpen } from '../src/motion/zoom.ts';

const box = (left: number, top: number, width: number, height: number) => () => ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top, toJSON: () => ({}) });

beforeEach(() => {
  document.documentElement.setAttribute('data-platform', 'android');
  Object.defineProperty(window, 'innerWidth', { value: 400, configurable: true });
  Object.defineProperty(window, 'innerHeight', { value: 800, configurable: true });
});
afterEach(async () => {
  await setMotion(false);
  document.body.innerHTML = '';
  document.body.removeAttribute(GROW_FROM);
  document.body.removeAttribute('style');
  document.documentElement.removeAttribute('data-platform');
  vi.unstubAllGlobals();
  delete (document as { startViewTransition?: unknown }).startViewTransition;
});

test('the_fab_keeps_its_box_for_new_task_to_grow_from_only_while_motion_is_on', async () => {
  const fab = document.createElement('button');
  fab.getBoundingClientRect = box(300, 700, 80, 56);
  document.body.append(fab);
  rememberOrigin(fab);
  expect(document.body.hasAttribute(GROW_FROM)).toBe(false);
  await setMotion(true);
  rememberOrigin(fab);
  expect(document.body.hasAttribute(GROW_FROM)).toBe(true);
  const at = (s: string): string => document.body.style.getPropertyValue(`--k-from-${s}`);
  expect([at('t'), at('r'), at('b'), at('l')]).toEqual(['700px', '20px', '44px', '300px']);
  // switched off later: forgotten, New task opens the plain way
  await setMotion(false);
  rememberOrigin(fab);
  expect(document.body.hasAttribute(GROW_FROM)).toBe(false);
  expect(at('t')).toBe('');
  // the browser never keeps one
  await setMotion(true);
  document.documentElement.removeAttribute('data-platform');
  rememberOrigin(fab);
  expect(document.body.hasAttribute(GROW_FROM)).toBe(false);
});

test('new_tasks_leaving_copy_keeps_the_frame_around_the_page_and_plays_the_pages_exit', async () => {
  await setMotion(true);
  document.body.innerHTML =
    '<div data-kit="frame" data-behind data-page="main" data-layout="stack"><nav data-kit="frame-nav">n</nav>' +
    '<div data-kit="frame-body"><section data-kit="frame-pane" data-pane="list">list</section>' +
    '<main id="m" data-kit="frame-pane" data-pane="main"><textarea id="p">draft</textarea></main></div></div>';
  const frame = document.querySelector<HTMLElement>('[data-kit="frame"]')!;
  const main = document.getElementById('m')!;
  main.getBoundingClientRect = box(0, 0, 400, 800);
  main.style.setProperty('animation-name', 'k-android-shrink'); // the look's exit (the motion sheet isn't parsed here)
  leave(main, 'new-task', frame);
  const ghost = document.querySelector<HTMLElement>('body > [data-leaving]')!;
  expect(ghost.getAttribute('data-leaving')).toBe('new-task');
  expect(ghost.hasAttribute('data-leave-wrap')).toBe(true);
  // the frame and its body as they were (attributes only), then the page with its content; nothing else
  expect([ghost.getAttribute('data-kit'), ghost.getAttribute('data-page'), ghost.hasAttribute('data-behind')]).toEqual(['frame', 'main', true]);
  expect([...ghost.children].map((c) => c.getAttribute('data-kit'))).toEqual(['frame-body']);
  const pane = ghost.querySelector('[data-kit="frame-pane"]')!;
  expect(ghost.querySelectorAll('[data-kit="frame-pane"]')).toHaveLength(1);
  expect(pane.getAttribute('data-pane')).toBe('main');
  expect(pane.textContent).toContain('draft');
  expect(ghost.querySelector('[id]')).toBeNull();
  expect(ghost.inert).toBe(true);
  // it goes when the page's exit ends, not the frame's
  ghost.dispatchEvent(new Event('animationend'));
  expect(document.querySelector('[data-leaving]')).not.toBeNull();
  pane.dispatchEvent(new Event('animationend', { bubbles: true }));
  expect(document.querySelector('[data-leaving]')).toBeNull();
});

const transitions = () => {
  class ViewTransition {}
  Object.defineProperty(ViewTransition.prototype, 'types', { get: () => new Set() });
  vi.stubGlobal('ViewTransition', ViewTransition);
  const runs: { types: string[]; marked: boolean[]; finish: () => void }[] = [];
  (document as unknown as { startViewTransition: unknown }).startViewTransition = (o: { update: () => void; types: string[] }) => {
    const marked = [...document.querySelectorAll('[data-zooming]')].map(() => true);
    let finish!: () => void;
    const finished = new Promise<void>((r) => (finish = r));
    runs.push({ types: o.types, marked, finish });
    o.update();
    return { ready: Promise.resolve(), finished, updateCallbackDone: Promise.resolve() };
  };
  return runs;
};

test('a_picture_zooms_out_of_its_thumbnail_and_back_into_the_one_it_shows', async () => {
  const runs = transitions();
  const [a, b] = [document.createElement('img'), document.createElement('img')];
  document.body.append(a, b);
  // motion off: the viewer just opens
  const open = vi.fn();
  zoomOpen(a, open);
  expect(open).toHaveBeenCalledTimes(1);
  expect(runs).toHaveLength(0);
  await setMotion(true);
  // open: the thumbnail is the shared element in the old picture, and not in the new one (the viewer's image is)
  let during: boolean | undefined;
  zoomOpen(a, () => (during = a.hasAttribute('data-zooming')));
  expect(runs[0]?.types).toEqual(['zoom-in']);
  expect(runs[0]?.marked).toEqual([true]);
  expect(during).toBe(false);
  // close on the second picture: that thumbnail is marked in the new picture until the transition ends
  zoomClose(() => b, () => undefined);
  expect(runs[1]?.types).toEqual(['zoom-out']);
  expect(b.hasAttribute('data-zooming')).toBe(true);
  runs[1]!.finish();
  await Promise.resolve();
  await Promise.resolve();
  expect(b.hasAttribute('data-zooming')).toBe(false);
  // no thumbnail (scrolled away, gone): it still opens, without a zoom
  const plain = vi.fn();
  zoomOpen(undefined, plain);
  expect(plain).toHaveBeenCalledTimes(1);
});
