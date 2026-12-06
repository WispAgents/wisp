// ADR-0165 §4: a Back gesture whose Back is a page's (a task to its list) drives the Back transition: the navigation
// runs once inside it, the app's Back on release finishes it rather than going Back twice, a cancel puts the task back.
// Any other Back isn't scrubbed.
import { expect, test, vi } from 'vitest';
import { createNavigation, createScope, memoryHistory, type Navigation } from '@wisp/client';
import type { BackScrub } from '@wisp/ui';
import { createBackGesture } from '../src/frame/back-gesture.ts';

const setup = (on = true, layerOpen: () => boolean = () => false) => {
  const history = memoryHistory('/');
  const nav = createNavigation({ scope: createScope('t'), width: 390, history });
  const scrubs: { edge: string; update: () => void; scrub: BackScrub & { calls: string[]; restore?: () => void } }[] = [];
  const gesture = createBackGesture({
    nav,
    on: () => on,
    layerOpen,
    order: () => [],
    scrub: (edge, update) => {
      const calls: string[] = [];
      const scrub = {
        calls,
        progress: (p: number) => void calls.push(`progress ${p}`),
        commit: () => void calls.push('commit'),
        cancel(restore: () => void) {
          calls.push('cancel');
          this.restore = restore;
        },
      } as BackScrub & { calls: string[]; restore?: () => void };
      scrubs.push({ edge, update, scrub });
      return scrub;
    },
  });
  // a page transition that writes at once (the shell's runs the gesture's own navigations so)
  nav.setTransition?.((_from, _to, apply) => apply());
  return { nav, history, gesture, scrubs };
};

/** The app's Back (boot.ts back()): a holder first, then the back intent. */
const appBack = (nav: Navigation): void => {
  if (nav.takeBack?.()) return;
  nav.navigate({ t: 'back' });
};

test('a_back_from_a_task_runs_once_inside_the_gesture_and_the_release_finishes_it', () => {
  const { nav, gesture, scrubs } = setup();
  nav.navigate({ t: 'openTask', id: 'p:a' as never });
  gesture.handle({ phase: 'start', edge: 'left' });
  expect(scrubs).toHaveLength(1);
  expect(nav.nav().main.kind).toBe('task'); // the transition hasn't captured the old page yet
  scrubs[0]!.update(); // it has: the Back runs
  expect(nav.nav().main.kind).toBe('home');
  gesture.handle({ phase: 'progress', edge: 'left', progress: 0.3 });
  appBack(nav); // Android's release, the edge swipe's commit
  expect(scrubs[0]!.scrub.calls).toEqual(['progress 0.3', 'commit']);
  expect(nav.nav().main.kind).toBe('home'); // not Back twice
  // the next Back is the app's own again
  gesture.handle({ phase: 'progress', edge: 'left', progress: 0.9 });
  expect(scrubs[0]!.scrub.calls).toHaveLength(2);
});

test('a_cancel_plays_back_and_restores_the_task_as_it_was', () => {
  const { nav, history, gesture, scrubs } = setup();
  nav.navigate({ t: 'openTask', id: 'p:a' as never });
  const url = history.read();
  gesture.handle({ phase: 'start', edge: 'right' });
  expect(scrubs[0]!.edge).toBe('right');
  scrubs[0]!.update();
  gesture.handle({ phase: 'cancel' });
  expect(scrubs[0]!.scrub.calls).toEqual(['cancel']);
  scrubs[0]!.scrub.restore!();
  expect(nav.nav().main).toEqual({ kind: 'task', id: 'p:a' });
  expect(history.read()).toBe(url);
  // over: the app's Back goes Back the usual way
  appBack(nav);
  expect(nav.nav().main.kind).toBe('home');
});

test('a_release_before_the_old_page_is_captured_still_goes_back_once', () => {
  const { nav, gesture, scrubs } = setup();
  nav.navigate({ t: 'openTask', id: 'p:a' as never });
  gesture.handle({ phase: 'start', edge: 'left' });
  appBack(nav); // a flick quicker than a frame
  expect(nav.nav().main.kind).toBe('task');
  scrubs[0]!.update();
  expect(nav.nav().main.kind).toBe('home');
  expect(scrubs[0]!.scrub.calls).toEqual(['commit']);
});

test('nothing_is_scrubbed_with_animations_off_or_when_back_is_not_a_pages', () => {
  const off = setup(false);
  off.nav.navigate({ t: 'openTask', id: 'p:a' as never });
  off.gesture.handle({ phase: 'start', edge: 'left' });
  expect(off.scrubs).toHaveLength(0);
  // on the list there's no page to go back from: Back is the app's (it may leave)
  const { nav, gesture, scrubs } = setup();
  gesture.handle({ phase: 'start', edge: 'left' });
  expect(scrubs).toHaveLength(0);
  // a held page (New task over the list) takes Back itself
  const held = vi.fn(() => true);
  nav.holdBack?.(held);
  appBack(nav);
  expect(held).toHaveBeenCalledTimes(1);
  // a progress or cancel with no gesture under way does nothing
  gesture.handle({ phase: 'progress', edge: 'left', progress: 0.5 });
  gesture.handle({ phase: 'cancel' });
  expect(scrubs).toHaveLength(0);
});

// R2-01: a menu, sheet or dialog open over the task: the gesture is the overlay's Back, so the page isn't scrubbed (it
// went back under the overlay, and the release closed both)
test('a_back_gesture_with_an_overlay_open_leaves_the_page_where_it_is', () => {
  let open = true;
  const { nav, gesture, scrubs } = setup(true, () => open);
  nav.navigate({ t: 'openTask', id: 'p:a' as never });
  gesture.handle({ phase: 'start', edge: 'left' });
  gesture.handle({ phase: 'progress', edge: 'left', progress: 0.5 });
  expect(scrubs).toHaveLength(0);
  expect(nav.nav().main.kind).toBe('task');
  open = false; // the release closed the overlay (closeTopLayer); the next gesture is the page's
  gesture.handle({ phase: 'start', edge: 'left' });
  expect(scrubs).toHaveLength(1);
});

// IOS-13: the iPhone's edge swipe is Back on every page whatever Settings → Animations says; off, its commit is a plain
// Back (nothing scrubbed), on, the page follows the finger
test('the_iphone_edge_swipe_goes_back_with_animations_off_too', async () => {
  // check:allow dynamic-import-in-test the wiring pulls in the kit's components; only this test needs it, the rest stay plain
  const { wireBackGesture } = await import('../src/frame/back-gesture-wire.ts');
  const touch = (type: string, x: number): Event => {
    const e = new Event(type, { cancelable: true, bubbles: true });
    Object.defineProperty(e, 'touches', { value: type === 'touchend' ? [] : [{ clientX: x, clientY: 300 }] });
    return e;
  };
  const nav = createNavigation({ scope: createScope('t'), width: 390, history: memoryHistory('/') });
  const win = Object.assign(new EventTarget(), { innerWidth: 400 });
  const phases: string[] = [];
  win.addEventListener('wisp-back', (e) => void phases.push((e as CustomEvent<{ phase: string }>).detail.phase));
  const stops: (() => void)[] = [];
  const platform = { onBack: () => () => {} };
  wireBackGesture({ nav, platform, look: 'ios', motion: () => false, order: () => [], win, add: (stop) => void stops.push(stop) });
  win.dispatchEvent(touch('touchstart', 6));
  win.dispatchEvent(touch('touchmove', 40));
  win.dispatchEvent(touch('touchmove', 330));
  win.dispatchEvent(touch('touchend', 330));
  expect(phases.filter((p) => p !== 'progress')).toEqual(['start', 'commit']);
  // switching the app's shell off unbinds it
  for (const stop of stops) stop();
  phases.length = 0;
  win.dispatchEvent(touch('touchstart', 6));
  win.dispatchEvent(touch('touchmove', 330));
  expect(phases).toEqual([]);
  // Android has its own predictive Back: no edge swipe of the kit's
  const android = Object.assign(new EventTarget(), { innerWidth: 400 });
  android.addEventListener('wisp-back', (e) => void phases.push((e as CustomEvent<{ phase: string }>).detail.phase));
  wireBackGesture({ nav, platform, look: 'android', motion: () => true, order: () => [], win: android, add: () => {} });
  android.dispatchEvent(touch('touchstart', 6));
  android.dispatchEvent(touch('touchmove', 330));
  expect(phases).toEqual([]);
});
