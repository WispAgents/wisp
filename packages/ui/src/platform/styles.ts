// The phone apps' stylesheets (ADR-0065 §5): each look's tokens (@wisp/tokens platform-<look>.css) and,
// from build step 3 on, the kit's variants for it. They are split out of the kit's one stylesheet on
// purpose: the browser never loads them, so its initial CSS stays as it is (ADR-0011). The shell loads
// the page's look once, when it sets `data-platform`; the phone app's own bundle may import
// `@wisp/ui/styles/android` | `ios` up front instead, so its first paint already has them.

import type { Look } from './look.ts';
import { phoneOverlays } from '../controls/phone-part.ts';
import { afterFirstScreen } from '../controls/lazy-part.ts';
import { binders } from '../gestures/binders-part.ts';
import { swipePart } from '../shell-list/swipe-part.ts';
import { virtualPhone } from '../layout/virtual-phone-part.ts';
import { loadPhoneStage } from '../app/phone-stage-load.ts';

const LOADERS: Record<Exclude<Look, 'web'>, () => Promise<unknown>> = {
  android: () => import('./android-styles.ts'),
  ios: () => import('./ios-styles.ts'),
};

/** each look's landscape sheet (css/platform/<look>-landscape.css): a phone that starts in portrait gets it after the
 *  first screen, so the portrait first screen doesn't carry it (ADR-0138) and a turn to landscape already has it */
const LANDSCAPE: Record<Exclude<Look, 'web'>, () => Promise<unknown>> = {
  android: () => import('./android-landscape-styles.ts'),
  ios: () => import('./ios-landscape-styles.ts'),
};

/** the compact height (a phone in landscape), as the sheets' media queries say it */
export const LANDSCAPE_QUERY = '(not (min-height: 480px))';

/** Loads the look's landscape sheet now when the screen is in landscape (with the look, before the frame draws), else
 *  once the first screen is drawn. */
export function loadLandscape(look: Exclude<Look, 'web'>, matches: (q: string) => boolean): Promise<void> {
  const load = (): Promise<void> => LANDSCAPE[look]().then(() => undefined);
  if (matches(LANDSCAPE_QUERY)) return load();
  afterFirstScreen(() => void load().catch(() => undefined));
  return Promise.resolve();
}

/** what the page's look loads, once it's asked for (the browser's: nothing) */
const ready: { look: Promise<void> } = { look: Promise.resolve() };

/** Settles once the page's look has its rows' code (at once in the browser): a list waits for it before its first rows,
 *  so a phone's rows are drawn in their Swipe from the start (shell-list/swipe-part.ts). A failed load settles it too
 *  (the rows draw without swipes). */
export const platformReady = (): Promise<void> => ready.look;

/** Loads a phone look's stylesheet and frame, and the overlays' phone halves after the first screen (once; a second
 * call reuses them). The browser's look loads nothing. */
export function loadPlatformStyles(look: Look): Promise<void> {
  if (look === 'web') return Promise.resolve();
  // the overlays' phone halves: no overlay is open on the first screen (ADR-0105), so they come once it's drawn, or
  // with a control's first press (lazy-part.ts), whichever is first
  afterFirstScreen(() => void phoneOverlays.load().catch(() => undefined));
  // the phone frame (app/PhoneStage.tsx), the touch binders (gestures/binders-part.ts), the row's Swipe and the list's
  // phone half (a fling, the pull's indicator: layout/virtual-phone-part.ts) come with it
  const rows = Promise.all([binders.load(), swipePart.load(), virtualPhone.load()]).then(() => undefined);
  // the list waits only for its rows' code (Swipe, the binders, the list's phone half), never the stylesheet's fetch
  ready.look = rows.catch(() => undefined);
  const matches = (q: string): boolean => globalThis.matchMedia?.(q).matches === true;
  // the landscape sheet after the look's own, whose rules it overrides at the same specificity (source order decides)
  const sheets = LOADERS[look]().then(() => loadLandscape(look, matches));
  return Promise.all([sheets, loadPhoneStage(), rows]).then(() => undefined);
}
