// The iPhone's edge swipe to go Back (ADR-0165 §4, design/mobile-motion.md), where the app's web view has none of its
// own: a touch starting in the left edge zone (the one every other gesture leaves to the system, gesture-math.ts)
// that moves sideways is Back, its progress the share of the width; past half, or flicked, it commits. It reports
// what a native edge swipe would (start, progress, then commit or cancel), and the caller sends that on as the
// platform's Back events. Touch events, not pointer events: a pointer stream is cancelled once the browser pans.
import { swipePhase, swipeSpeed } from '../shell-list/swipe-math.ts';
import { edgeBackProgress, edgeBackRelease, edgeOf } from './gesture-math.ts';

export type EdgeBackEvent =
  | { readonly phase: 'start'; readonly edge: 'left' }
  | { readonly phase: 'progress'; readonly edge: 'left'; readonly progress: number }
  | { readonly phase: 'cancel' }
  | { readonly phase: 'commit' };

type Target = EventTarget & Pick<Window, 'innerWidth'>;

/** Listens on `w` for left-edge swipes and reports them to `emit`. Returns the stop. */
export function bindEdgeBack(w: Target, emit: (e: EdgeBackEvent) => void, now: () => number = () => performance.now()): () => void {
  let from: { readonly x: number; readonly y: number } | undefined;
  let on = false;
  let dx = 0;
  let samples: { x: number; t: number }[] = [];
  // a touch's moves and end go to the element it started on, also once Back has taken that page out of the document
  // (then they no longer reach the window): they're heard there
  let held: { readonly el: EventTarget; readonly off: () => void } | undefined;
  const reset = (): void => {
    held?.off();
    held = undefined;
    from = undefined;
    on = false;
    dx = 0;
    samples = [];
  };
  const move = (e: Event): void => {
    const t = (e as TouchEvent).touches[0];
    if (!from || !t) return;
    dx = t.clientX - from.x;
    samples.push({ x: t.clientX, t: now() });
    if (samples.length > 12) samples.shift();
    if (!on) {
      const phase = swipePhase(dx, t.clientY - from.y);
      if (phase === 'scroll' || (phase === 'swipe' && dx < 0)) return reset();
      if (phase !== 'swipe') return;
      on = true;
      emit({ phase: 'start', edge: 'left' });
    }
    // the page follows the finger, not the scroll under it
    if (e.cancelable) e.preventDefault();
    emit({ phase: 'progress', edge: 'left', progress: edgeBackProgress(dx, w.innerWidth) });
  };
  const end = (): void => {
    if (on) emit(edgeBackRelease(dx, w.innerWidth, swipeSpeed(samples)) === 'commit' ? { phase: 'commit' } : { phase: 'cancel' });
    reset();
  };
  const cancel = (): void => {
    if (on) emit({ phase: 'cancel' });
    reset();
  };
  const start = (e: Event): void => {
    const touches = (e as TouchEvent).touches;
    const t = touches[0];
    // a swipe whose end never came (a second finger, a lost touch) ends as a cancel: no page is left half gone
    if (on) emit({ phase: 'cancel' });
    reset();
    if (touches.length !== 1 || !t || edgeOf(t.clientX, w.innerWidth) !== 'left') return;
    from = { x: t.clientX, y: t.clientY };
    samples = [{ x: t.clientX, t: now() }];
    const el = e.target ?? w;
    const opts = { passive: false } as const;
    el.addEventListener('touchmove', move, opts);
    el.addEventListener('touchend', end);
    el.addEventListener('touchcancel', cancel);
    held = {
      el,
      off: () => {
        el.removeEventListener('touchmove', move);
        el.removeEventListener('touchend', end);
        el.removeEventListener('touchcancel', cancel);
      },
    };
  };
  w.addEventListener('touchstart', start, { passive: true, capture: true });
  return () => {
    w.removeEventListener('touchstart', start, { capture: true });
    reset();
  };
}
