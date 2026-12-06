// Back by gesture (ADR-0165 §4, design/mobile-motion.md): the Back transition, paused and driven by the gesture.
// Android's predictive Back and the iPhone's edge swipe show the page underneath while the finger moves; letting go
// past the line plays the rest, before it plays back and the page is put back as it was. The shell says when (a
// gesture whose Back is a page's Back); the kit draws it: a root view transition typed `back-from-<edge>`, drawn by
// css/platform/<look>-motion.css, its animations paused and their time set from the gesture's progress.
import { documentLook, type Look } from '../platform/look.ts';
import { motionOn } from './page-motion.ts';

export type BackEdge = 'left' | 'right';

/** A Back gesture under way: `progress` follows the finger (0–1), then one of `commit` or `cancel` ends it. */
export interface BackScrub {
  progress(p: number): void;
  /** plays the rest of the Back transition: the navigation already happened */
  commit(): void;
  /** plays it back to the start, then `restore` puts the page back under the old one's picture, which then lifts */
  cancel(restore: () => void): void;
}

type Phone = Exclude<Look, 'web'>;

/** The share of the Back transition the gesture drives. Android's last 30 % is the commit (M3 predictive Back: the
 *  page fades out while shrinking .9 → .88), the iPhone's pop follows the finger to the end. */
export const SCRUB_SPAN: Readonly<Record<Phone, number>> = { android: 0.7, ios: 1 };
/** The longest the rest takes once let go: M3 predictive Back's commit 200 ms; UIKit's pop finishes in about 250. */
export const SCRUB_COMMIT_MS: Readonly<Record<Phone, number>> = { android: 200, ios: 250 };
/** The longest a cancelled gesture takes to settle back (M3: 250 ms decelerate; UIKit about the same). */
export const SCRUB_CANCEL_MS = 250;

/** The animation's time for a gesture `p` of the way on this look. Pure. */
export const scrubTime = (look: Phone, p: number, end: number): number => Math.min(1, Math.max(0, p)) * SCRUB_SPAN[look] * end;

/** The playback rate that covers `left` ms of animation in at most `most` ms, never slower than its own pace. Pure. */
export const catchUp = (left: number, most: number): number => (left <= 0 || most <= 0 ? 1 : left / Math.min(left, most));

type Transition = { finished: Promise<void>; ready: Promise<void>; updateCallbackDone: Promise<void>; skipTransition(): void };
type WithTransitions = Pick<Document, 'documentElement' | 'getAnimations'> & {
  startViewTransition?: (o: { update: () => void; types: string[] }) => Transition;
  defaultView?: { requestAnimationFrame(fn: () => void): number } | null;
};

const onVt = (a: Animation): boolean => {
  const fx = a.effect as KeyframeEffect | null;
  return typeof fx?.pseudoElement === 'string' && fx.pseudoElement.startsWith('::view-transition');
};
const endOf = (a: Animation): number => Number(a.effect?.getComputedTiming().endTime ?? 0);
const timeOf = (a: Animation): number => Number(a.currentTime ?? 0);

/**
 * Starts the Back transition from `edge` for a gesture: `update` (the Back navigation) runs once, when the old page is
 * captured. Undefined where nothing moves (motion off, the browser, no View Transition types): the gesture's end then
 * goes Back the usual way.
 */
export function scrubBack(edge: BackEdge, update: () => void, doc: WithTransitions | undefined = globalThis.document as WithTransitions | undefined): BackScrub | undefined {
  return motionOn() ? scrub(edge, update, doc, false) : undefined;
}

/**
 * The iPhone's edge swipe (IOS-32, owner 2026-12-06): direct manipulation, so the page follows the finger whether
 * Settings → Animations is on or off and under Reduce Motion too, as iOS's own back swipe does. Only what follows the
 * release changes: with motion off or reduced the rest (or the way back) lands at once instead of playing out. Its
 * look's sheet must be loaded (loadPageMotion: the shell's wiring asks for it). Undefined in the browser or without
 * View Transition types.
 */
export function scrubEdgeBack(edge: BackEdge, update: () => void, doc: WithTransitions | undefined = globalThis.document as WithTransitions | undefined): BackScrub | undefined {
  const reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  return scrub(edge, update, doc, !motionOn() || reduced);
}

/** The longest the end of a scrub takes when it lands at once: a frame's worth, so the transition still ends cleanly. */
const AT_ONCE_MS = 1;

function scrub(edge: BackEdge, update: () => void, doc: WithTransitions | undefined, atOnce: boolean): BackScrub | undefined {
  const typed = typeof ViewTransition !== 'undefined' && 'types' in ViewTransition.prototype;
  const look = doc ? documentLook(doc) : 'web';
  if (!doc || look === 'web' || typeof doc.startViewTransition !== 'function' || !typed) return undefined;
  let ran = false;
  const once = (): void => {
    if (ran) return;
    ran = true;
    update();
  };
  let vt: Transition;
  try {
    vt = doc.startViewTransition({ update: once, types: [`back-from-${edge}`] });
  } catch {
    once();
    return undefined;
  }
  vt.finished.catch(() => undefined);
  vt.updateCallbackDone.catch(() => once());

  let p = 0;
  let anims: Animation[] | undefined;
  // keeps the transition up while every animation is paused or played back (it ends when they all finish)
  let hold: Animation | undefined;
  let end: (() => void) | undefined;
  // the next frame, or at once where there are none (a document without a window)
  const frame = (fn: () => void): void => {
    if (doc.defaultView) doc.defaultView.requestAnimationFrame(fn);
    else fn();
  };
  const seek = (): void => anims?.forEach((a) => (a.currentTime = scrubTime(look, p, endOf(a))));
  const commit = (): void => {
    hold?.cancel();
    for (const a of anims ?? []) {
      a.playbackRate = catchUp(endOf(a) - timeOf(a), atOnce ? AT_ONCE_MS : SCRUB_COMMIT_MS[look]);
      a.play();
    }
  };
  const cancel = (restore: () => void): void => {
    const back = anims ?? [];
    for (const a of back) {
      a.playbackRate = -catchUp(timeOf(a), atOnce ? AT_ONCE_MS : SCRUB_CANCEL_MS);
      a.play();
    }
    void Promise.all(back.map((a) => a.finished.catch(() => undefined))).then(() => {
      // at the start the old page's picture covers the screen: the page goes back under it, is drawn, then it lifts
      restore();
      frame(() =>
        frame(() => {
          vt.skipTransition();
          hold?.cancel();
        }),
      );
    });
  };
  vt.ready.then(
    () => {
      hold = doc.documentElement.animate([{ opacity: 1 }, { opacity: 1 }], { duration: 60_000, pseudoElement: '::view-transition' });
      anims = doc.getAnimations().filter((a) => a !== hold && onVt(a));
      for (const a of anims) a.pause();
      seek();
      end?.();
    },
    () => {
      // refused or skipped: the navigation stands (update ran or runs); an end waiting runs as a commit
      anims = [];
      end?.();
    },
  );
  let done = false;
  return {
    progress(next) {
      if (done) return;
      p = next;
      seek();
    },
    commit() {
      if (done) return;
      done = true;
      if (anims) commit();
      else end = commit;
    },
    cancel(restore) {
      if (done) return;
      done = true;
      if (anims) cancel(restore);
      else end = () => cancel(restore);
    },
  };
}
