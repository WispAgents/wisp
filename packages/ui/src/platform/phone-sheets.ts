// Each phone look's landscape and tablet sheets (ADR-0138's phone CSS budget): loaded with the look when the window is
// what they're for, else right after the first screen, so turning or unfolding the phone already has them. Imported by
// the looks' own style modules only, so the browser never downloads this.
import type { Look } from './look.ts';
import { afterFirstScreen } from '../controls/lazy-part.ts';

/** the compact height (a phone in landscape), as the landscape sheets' media queries say it */
export const LANDSCAPE_QUERY = '(not (min-height: 480px))';
/** a tablet or an unfolded foldable (the medium width class at a regular height), as the tablet sheets' media queries say */
export const TABLET_QUERY = '(min-width: 600px) and (min-height: 480px)';

const LANDSCAPE: Record<Exclude<Look, 'web'>, () => Promise<unknown>> = {
  android: () => import('./android-landscape-styles.ts'),
  ios: () => import('./ios-landscape-styles.ts'),
};
const TABLET: Record<Exclude<Look, 'web'>, () => Promise<unknown>> = {
  android: () => import('./android-tablet-styles.ts'),
  ios: () => import('./ios-tablet-styles.ts'),
};

/** A sheet now when the window is what it's for (with the look, before the frame draws), else once the first screen is
 *  drawn. */
function sheetFor(load: () => Promise<unknown>, query: string, matches: (q: string) => boolean): Promise<void> {
  const now = (): Promise<void> => load().then(() => undefined);
  if (matches(query)) return now();
  afterFirstScreen(() => void now().catch(() => undefined));
  return Promise.resolve();
}

/** The look's landscape sheet: now in landscape, else after the first screen. */
export const loadLandscape = (look: Exclude<Look, 'web'>, matches: (q: string) => boolean): Promise<void> => sheetFor(LANDSCAPE[look], LANDSCAPE_QUERY, matches);
/** The look's tablet sheet: now on a tablet or an unfolded foldable, else after the first screen. */
export const loadTablet = (look: Exclude<Look, 'web'>, matches: (q: string) => boolean): Promise<void> => sheetFor(TABLET[look], TABLET_QUERY, matches);

/** Both, after the look's own sheet, whose rules they override at the same specificity (source order decides); their
 *  media queries never overlap (under 480 tall, 480 and up). */
export const sheetsFor = (look: Exclude<Look, 'web'>, matches: (q: string) => boolean): Promise<unknown> => Promise.all([loadLandscape(look, matches), loadTablet(look, matches)]);
