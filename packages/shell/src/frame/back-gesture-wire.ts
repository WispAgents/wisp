// Back by gesture, wired into a phone app's shell (ADR-0165 §4): the controller (back-gesture.ts) with the kit's scrub,
// the platform's Back events and, on the iPhone, the kit's edge swipe. The shell loads this with `import()` in a phone
// look only, so the browser's and the desktop app's first screen never carry it (ADR-0011).
import { bindEdgeBack, scrubBack } from '@wisp/ui';
import { createBackGesture, type BackGesture, type BackGestureOptions } from './back-gesture.ts';
import type { Platform } from '../platform/types.ts';

export interface BackGestureWiring {
  readonly nav: BackGestureOptions['nav'];
  readonly platform: Pick<Platform, 'onBack'>;
  readonly look: 'android' | 'ios';
  /** Settings → Animations */
  readonly motion: () => unknown;
  readonly order: () => readonly string[];
  /** the page's window: the iPhone's edge swipe listens on it and sends its events there */
  readonly win: (EventTarget & Pick<Window, 'innerWidth'>) | null | undefined;
  readonly add: (stop: () => void) => void;
}

/** The phone apps' Back by gesture, wired. Its stops go to `add`. */
export function wireBackGesture(o: BackGestureWiring): BackGesture {
  const gesture = createBackGesture({ nav: o.nav, on: () => o.motion() === true, order: o.order, scrub: scrubBack });
  o.add(o.platform.onBack((e) => gesture.handle(e)));
  // the iPhone's web view has no edge swipe of its own: the kit's stands in, sent on as the platform's Back events
  // (`wisp-back`, what a native one sends), so the shell and the app's Back hear it the same way. Always on (IOS-13): an
  // iPhone user goes Back from the left edge on every page. Settings → Animations only decides whether the page follows
  // the finger (the gesture above scrubs only then); off, the swipe's commit is a plain Back.
  const win = o.win;
  if (o.look === 'ios' && win) o.add(bindEdgeBack(win, (detail) => void win.dispatchEvent(new CustomEvent('wisp-back', { detail }))));
  return gesture;
}
