// Back by gesture in the phone apps (ADR-0165 §4, design/mobile-motion.md): Android's predictive Back and the iPhone's
// edge swipe drive the Back page transition. When the gesture starts and its Back is a page's Back (a task to its
// list), the Back navigation runs inside a transition the kit pauses; the gesture's progress moves it, its commit plays
// the rest, its cancel plays it back and puts what was open back (a `restore`, so history is as it was). Any other Back
// (an overlay, a held page such as New task, nothing to go back to) isn't scrubbed: its commit goes Back the usual way.
import { navigate, untracked, type Nav, type Navigation } from '@wisp/client';
import type { BackScrub } from '@wisp/ui';
import { topLayer } from '@wisp/ui/pure';
import { navMotion } from './nav-motion.ts';
import type { BackEvent } from '../platform/types.ts';

export interface BackGestureOptions {
  readonly nav: Pick<Navigation, 'nav' | 'navigate' | 'holdBack'>;
  /** Settings → Animations */
  readonly on: () => boolean;
  /** the list's order (next vs previous task), as navMotion reads it */
  readonly order: () => readonly string[];
  /** the kit's scrubBack */
  readonly scrub: (edge: 'left' | 'right', update: () => void) => BackScrub | undefined;
  /** an overlay open over the page (the kit's topLayer) */
  readonly layerOpen?: () => unknown;
}

export interface BackGesture {
  /** a platform Back event; `commit` comes through Back itself (takeBack), not here */
  handle(e: BackEvent): void;
  /** true while the gesture's own navigations run: the shell's page transition applies them at once */
  direct(): boolean;
}

export function createBackGesture(o: BackGestureOptions): BackGesture {
  let session: { readonly scrub: BackScrub; readonly before: Nav; readonly release: () => void } | undefined;
  let directly = false;
  const direct = (fn: () => void): void => {
    directly = true;
    try {
      fn();
    } finally {
      directly = false;
    }
  };
  const end = (): void => {
    session?.release();
    session = undefined;
  };
  const start = (edge: 'left' | 'right'): void => {
    // a menu, sheet or dialog open: Back closes it (closeTopLayer, on the commit), the page stays put under it (R2-01)
    if (session || !untracked(o.on) || (o.layerOpen ?? topLayer)()) return;
    const before = untracked(o.nav.nav);
    if (navMotion(before, navigate(before, { t: 'back' }), untracked(o.order)) !== 'back') return;
    const scrub = o.scrub(edge, () => direct(() => o.nav.navigate({ t: 'back' })));
    if (!scrub) return;
    // the app's Back (Android's on release, the edge swipe's commit) lands here first: it finishes this gesture rather
    // than going Back a second time. The gesture's own Back, inside the transition, passes by.
    const release =
      o.nav.holdBack?.(() => {
        if (directly) return false;
        if (session?.scrub !== scrub) return false;
        scrub.commit();
        end();
        return true;
      }) ?? (() => {});
    session = { scrub, before, release };
  };
  return {
    direct: () => directly,
    handle(e) {
      switch (e.phase) {
        case 'start':
          return start(e.edge);
        case 'progress':
          return session?.scrub.progress(e.progress);
        case 'cancel': {
          const s = session;
          if (!s) return;
          end();
          return s.scrub.cancel(() => direct(() => o.nav.navigate({ t: 'restore', to: s.before })));
        }
        case 'commit':
          return;
      }
    },
  };
}
