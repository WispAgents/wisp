// Back by gesture, wired into a phone app's shell (ADR-0165 §4): the controller (back-gesture.ts) with the kit's scrub,
// the platform's Back events and, on the iPhone, the kit's edge swipe. The shell loads this with `import()` in a phone
// look only, so the browser's and the desktop app's first screen never carry it (ADR-0011).
import { bindEdgeBack, loadPageMotion, scrubBack, scrubEdgeBack } from '@wisp/ui';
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
  // Android's predictive Back moves the page with Animations on only. The iPhone's edge swipe is direct manipulation:
  // the page follows the finger with Animations on or off (IOS-32, owner 2026-12-06, as iOS's own back swipe under
  // Reduce Motion); with them off its release lands at once (scrubEdgeBack)
  const ios = o.look === 'ios';
  const gesture = createBackGesture({ nav: o.nav, on: () => ios || o.motion() === true, order: o.order, scrub: ios ? scrubEdgeBack : scrubBack });
  o.add(o.platform.onBack((e) => gesture.handle(e)));
  // the iPhone's web view has no edge swipe of its own: the kit's stands in, sent on as the platform's Back events
  // (`wisp-back`, what a native one sends), so the shell and the app's Back hear it the same way. Always on (IOS-13): an
  // iPhone user goes Back from the left edge on every page, and the page follows the finger with Animations on or off
  // (IOS-32, above).
  const win = o.win;
  if (ios && win) {
    // the pop it drives is drawn by the look's motion sheet, which Animations off never loads: load it now (this module
    // itself loads after the first screen, ADR-0011)
    loadPageMotion().catch(() => undefined);
    const send = (detail: unknown): void => void win.dispatchEvent(new CustomEvent('wisp-back', { detail }));
    o.add(bindEdgeBack(win, send));
  }
  return gesture;
}
