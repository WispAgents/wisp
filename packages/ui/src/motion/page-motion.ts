// Page transitions in the phone apps (ADR-0165, design/mobile-motion.md). The shell says what a navigation *is*
// (deeper, back, the next or previous task, another destination, or nothing to come from); the kit decides how that
// moves on this look: a root view transition of that type, drawn by css/platform/<look>-motion.css. The browser, a
// look without View Transition types (iOS before 18) and a navigation with no origin swap at once.
import { documentLook, type Look } from '../platform/look.ts';

export type PageMotion =
  | 'forward'
  | 'back'
  | 'step-next'
  | 'step-prev'
  | 'tab'
  /** a picture opening from its thumbnail into the viewer, and closing back into it */
  | 'zoom-in'
  | 'zoom-out'
  | 'none';

const SHEETS: Record<Exclude<Look, 'web'>, () => Promise<unknown>> = {
  android: () => import('./android-motion.ts'),
  ios: () => import('./ios-motion.ts'),
};

/** this look's sheet once asked for (a failed fetch is tried again on the next call), and whether motion is on */
const loaded: { sheet?: Promise<unknown>; on: boolean } = { on: false };

/** Switches the phone apps' motion on or off (Settings → Animations): on loads the look's sheet first. Overlays' exits
 *  (./leave.ts) follow it; page transitions are asked per navigation by the shell. */
export function setMotion(on: boolean, doc: Document | undefined = globalThis.document): Promise<void> {
  if (!on) {
    loaded.on = false;
    return Promise.resolve();
  }
  return loadPageMotion(doc).then(() => {
    loaded.on = true;
  });
}

/** Whether motion is on and its sheet is here. */
export const motionOn = (): boolean => loaded.on;

/** Fetches this look's transitions (once): the shell calls it when page animations are switched on, so the phone's
 *  first screen never carries them (ADR-0138). Nothing in the browser. */
export function loadPageMotion(doc: Document | undefined = globalThis.document): Promise<void> {
  const look = documentLook(doc);
  if (look === 'web') return Promise.resolve();
  loaded.sheet ??= SHEETS[look]().catch((err: unknown) => {
    delete loaded.sheet;
    throw err;
  });
  return loaded.sheet.then(() => undefined);
}

type WithTransitions = Pick<Document, 'documentElement'> & {
  startViewTransition?: (o: { update: () => void; types: string[] }) => { finished: Promise<void>; ready: Promise<void>; updateCallbackDone: Promise<void> };
};

/** Whether this kind moves on this look (iOS tab bars switch at once: UITabBarController has no transition). Pure. */
export function moves(look: Look, kind: PageMotion): boolean {
  if (look === 'web' || kind === 'none') return false;
  return !(look === 'ios' && kind === 'tab');
}

/** Runs `update` (the navigation's state write) inside a view transition of its kind, or at once where nothing moves.
 *  `update` always runs exactly once, also when the browser skips or refuses the transition. The promise settles when
 *  the transition is over (at once without one); it never rejects. */
export function pageTransition(kind: PageMotion, update: () => void, doc: WithTransitions | undefined = globalThis.document as WithTransitions | undefined): Promise<void> {
  const typed = typeof ViewTransition !== 'undefined' && 'types' in ViewTransition.prototype;
  if (!doc || !moves(documentLook(doc), kind) || typeof doc.startViewTransition !== 'function' || !typed) {
    update();
    return Promise.resolve();
  }
  let ran = false;
  const once = (): void => {
    if (ran) return;
    ran = true;
    update();
  };
  try {
    const vt = doc.startViewTransition({ update: once, types: [kind] });
    // a transition skipped before its update ran (another started over it) still runs it; these only keep a refusal
    // from surfacing as an unhandled rejection
    vt.ready.catch(() => undefined);
    vt.updateCallbackDone.catch(() => once());
    return vt.finished.catch(() => undefined);
  } catch {
    once();
    return Promise.resolve();
  }
}
