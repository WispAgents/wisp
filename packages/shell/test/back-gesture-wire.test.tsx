// IOS-32 (owner 2026-12-06): the iPhone's left-edge Back swipe follows the finger whether Settings → Animations is on
// or off (direct manipulation, as iOS's own back swipe under Reduce Motion). Android's predictive Back stays behind
// Animations.
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { createNavigation, createScope, memoryHistory, signal } from '@wisp/client';
import { setMotion } from '@wisp/ui';
import { wireBackGesture } from '../src/frame/back-gesture-wire.ts';
import type { BackEvent } from '../src/platform/types.ts';

const touch = (type: string, x: number): Event => {
  const e = new Event(type, { cancelable: true, bubbles: true });
  Object.defineProperty(e, 'touches', { value: type === 'touchend' ? [] : [{ clientX: x, clientY: 300 }] });
  return e;
};

const vts: string[][] = [];
beforeEach(() => {
  class ViewTransition {}
  Object.defineProperty(ViewTransition.prototype, 'types', { get: () => new Set() });
  vi.stubGlobal('ViewTransition', ViewTransition);
  vi.stubGlobal('matchMedia', () => ({ matches: false }));
  // the browser's view transition, as far as the scrub asks: the update runs once the old page is captured
  Object.assign(document, {
    startViewTransition(o: { update: () => void; types: string[] }) {
      vts.push(o.types);
      const r = Promise.resolve().then(() => o.update());
      return { ready: new Promise<void>(() => {}), finished: new Promise<void>(() => {}), updateCallbackDone: r, skipTransition: () => {} };
    },
  });
});
afterEach(() => {
  vi.unstubAllGlobals();
  delete (document as { startViewTransition?: unknown }).startViewTransition;
  document.documentElement.removeAttribute('data-platform');
  vts.length = 0;
});

const wire = (look: 'ios' | 'android', motion: boolean) => {
  document.documentElement.setAttribute('data-platform', look);
  const nav = createNavigation({ scope: createScope('t'), width: 390, history: memoryHistory('/') });
  nav.setTransition?.((_f, _t, apply) => apply());
  nav.navigate({ t: 'openTask', id: 'p:a' as never });
  const win = Object.assign(new EventTarget(), { innerWidth: 400 }) as unknown as Window;
  let onBack: ((e: BackEvent) => void) | undefined;
  win.addEventListener('wisp-back', (e) => onBack?.((e as CustomEvent<BackEvent>).detail));
  const stops: (() => void)[] = [];
  const on = signal(motion);
  wireBackGesture({ nav, platform: { onBack: (fn) => ((onBack = fn), () => (onBack = undefined)) }, look, motion: on, order: () => [], win, add: (s) => void stops.push(s) });
  return { nav, win, back: (e: BackEvent) => onBack?.(e), stop: () => stops.forEach((s) => s()) };
};

for (const motion of [true, false])
  test(`the_iphones_edge_swipe_moves_the_page_with_the_finger_with_animations_${motion ? 'on' : 'off'}`, async () => {
    await setMotion(motion);
    const { nav, win, stop } = wire('ios', motion);
    win.dispatchEvent(touch('touchstart', 8));
    win.dispatchEvent(touch('touchmove', 40));
    // the swipe started the Back transition the finger drives (before this fix, with Animations off: nothing moved)
    expect(vts).toEqual([['back-from-left']]);
    await Promise.resolve();
    await Promise.resolve();
    expect(nav.nav().main.kind, 'the Back inside it ran once').toBe('home');
    stop();
    await setMotion(false);
  });

test('androids_predictive_back_still_moves_the_page_only_with_animations_on', async () => {
  for (const motion of [false, true]) {
    await setMotion(motion);
    const { win, back, stop } = wire('android', motion);
    // no edge swipe of the kit on Android: the system's predictive Back sends its own events
    win.dispatchEvent(touch('touchstart', 8));
    win.dispatchEvent(touch('touchmove', 40));
    expect(vts).toEqual([]);
    back({ phase: 'start', edge: 'left' });
    expect(vts, `animations ${motion ? 'on' : 'off'}`).toEqual(motion ? [['back-from-left']] : []);
    stop();
  }
  await setMotion(false);
});
