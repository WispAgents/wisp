// ADR-0165 §4: Back by gesture drives the Back transition. The kit pauses it, follows the gesture's progress, plays the
// rest on commit, and on cancel plays it back, then puts the page back under the old picture before it lifts.
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { catchUp, scrubBack, scrubEdgeBack, scrubTime } from '../src/motion/back-scrub.ts';
import { setMotion } from '../src/motion/page-motion.ts';
import { edgeBackProgress, edgeBackRelease } from '../src/gestures/gesture-math.ts';
import { bindEdgeBack, type EdgeBackEvent } from '../src/gestures/bind-edge.ts';

class FakeAnim {
  currentTime: number | null = 0;
  playbackRate = 1;
  state = 'running';
  readonly effect: { pseudoElement: string | null; getComputedTiming: () => { endTime: number } };
  readonly finished: Promise<FakeAnim>;
  done!: () => void;
  constructor(pseudo: string | null, end: number) {
    this.effect = { pseudoElement: pseudo, getComputedTiming: () => ({ endTime: end }) };
    this.finished = new Promise((r) => (this.done = () => r(this)));
  }
  pause(): void {
    this.state = 'paused';
  }
  play(): void {
    this.state = 'running';
  }
  cancel(): void {
    this.state = 'idle';
  }
}

const setup = (look: 'android' | 'ios') => {
  const html = document.createElement('html');
  html.setAttribute('data-platform', look);
  const old = new FakeAnim('::view-transition-old(root)', 300);
  const neu = new FakeAnim('::view-transition-new(root)', 300);
  const other = new FakeAnim(null, 1000); // a spinner somewhere: not the transition's
  const hold = new FakeAnim('::view-transition', 60_000);
  const log: string[] = [];
  let types: string[] = [];
  let ready!: () => void;
  const skip = vi.fn(() => log.push('skip'));
  Object.assign(html, { animate: () => hold });
  const doc = {
    documentElement: html,
    getAnimations: () => [old, neu, other, hold],
    defaultView: { requestAnimationFrame: (fn: () => void) => (fn(), 1) },
    startViewTransition(o: { update: () => void; types: string[] }) {
      types = o.types;
      const r = new Promise<void>((res) => (ready = res));
      // the browser captures the old page, then runs the update, then the animations are ready
      void Promise.resolve().then(() => {
        o.update();
        o.update();
        ready();
      });
      return { ready: r, finished: new Promise<void>(() => {}), updateCallbackDone: r, skipTransition: skip };
    },
  } as unknown as Parameters<typeof scrubBack>[2];
  return { doc, old, neu, other, hold, log, skip, types: () => types };
};

const tick = async (): Promise<void> => {
  for (let i = 0; i < 4; i++) await Promise.resolve();
};

beforeEach(async () => {
  class ViewTransition {}
  Object.defineProperty(ViewTransition.prototype, 'types', { get: () => new Set() });
  vi.stubGlobal('ViewTransition', ViewTransition);
  document.documentElement.setAttribute('data-platform', 'android');
  await setMotion(true);
});
afterEach(async () => {
  vi.unstubAllGlobals();
  await setMotion(false);
  document.documentElement.removeAttribute('data-platform');
});

test('the_gesture_drives_the_first_part_of_androids_back_and_all_of_the_iphones_pop', () => {
  expect(scrubTime('android', 0.5, 300)).toBeCloseTo(105); // 70 % of the animation is the gesture's
  expect(scrubTime('ios', 0.5, 540)).toBeCloseTo(270);
  expect(scrubTime('ios', 2, 540)).toBe(540);
  expect(scrubTime('ios', -1, 540)).toBe(0);
  // the rest takes at most the platform's time, never slower than the animation's own pace
  expect(catchUp(400, 250)).toBeCloseTo(1.6);
  expect(catchUp(90, 200)).toBe(1);
  expect(catchUp(0, 200)).toBe(1);
});

test('nothing_is_scrubbed_with_motion_off_in_the_browser_or_without_transition_types', async () => {
  const update = vi.fn();
  await setMotion(false);
  expect(scrubBack('left', update, setup('android').doc)).toBeUndefined();
  await setMotion(true);
  const web = setup('android');
  web.doc!.documentElement.removeAttribute('data-platform');
  expect(scrubBack('left', update, web.doc)).toBeUndefined();
  vi.unstubAllGlobals();
  expect(scrubBack('left', update, setup('android').doc)).toBeUndefined();
  expect(update).not.toHaveBeenCalled();
});

test('the_back_runs_once_and_its_animations_pause_and_follow_the_gesture', async () => {
  const s = setup('android');
  const update = vi.fn();
  const scrub = scrubBack('right', update, s.doc);
  expect(scrub).toBeDefined();
  expect(s.types()).toEqual(['back-from-right']);
  scrub!.progress(0.5); // before the animations are ready: kept, applied when they are
  await tick();
  expect(update).toHaveBeenCalledTimes(1);
  expect([s.old.state, s.neu.state]).toEqual(['paused', 'paused']);
  expect(s.old.currentTime).toBeCloseTo(105);
  scrub!.progress(1);
  expect(s.neu.currentTime).toBeCloseTo(210);
  // the transition's hold and anything that isn't the transition's are left alone
  expect(s.other.state).toBe('running');
  expect(s.other.currentTime).toBe(0);
  expect(s.hold.state).toBe('running');
});

test('letting_go_plays_the_rest_and_lets_the_transition_end', async () => {
  const s = setup('android');
  const scrub = scrubBack('left', vi.fn(), s.doc)!;
  await tick();
  scrub.progress(0.2);
  scrub.commit();
  expect([s.old.state, s.neu.state]).toEqual(['running', 'running']);
  expect(s.old.playbackRate).toBeGreaterThanOrEqual(1);
  expect(s.hold.state).toBe('idle');
  scrub.cancel(() => {}); // over: one end only
  expect(s.old.playbackRate).toBeGreaterThan(0);
});

test('a_cancel_plays_back_then_restores_under_the_old_picture_then_lifts_it', async () => {
  const s = setup('ios');
  const scrub = scrubBack('left', vi.fn(), s.doc)!;
  await tick();
  scrub.progress(0.4);
  scrub.cancel(() => s.log.push('restore'));
  expect(s.old.playbackRate).toBeLessThan(0);
  expect(s.old.state).toBe('running');
  expect(s.hold.state).toBe('running'); // keeps the transition up while it plays back
  expect(s.log).toEqual([]);
  s.old.done();
  s.neu.done();
  await tick();
  expect(s.log).toEqual(['restore', 'skip']);
  expect(s.hold.state).toBe('idle');
});

test('an_end_before_the_animations_are_ready_waits_for_them', async () => {
  const s = setup('ios');
  const scrub = scrubBack('left', vi.fn(), s.doc)!;
  scrub.commit();
  expect(s.old.state).toBe('running');
  await tick();
  expect(s.hold.state).toBe('idle');
  expect(s.old.state).toBe('running');
});

// IOS-32 (owner 2026-12-06): the iPhone's edge swipe is direct manipulation. With Animations off (or Reduce Motion)
// the page still follows the finger; only the end lands at once instead of playing out
for (const [name, motion, reduced] of [
  ['animations_off', false, false],
  ['reduce_motion', true, true],
] as const)
  test(`the_iphone_edge_swipe_follows_the_finger_with_${name}_and_its_end_lands_at_once`, async () => {
    await setMotion(motion);
    vi.stubGlobal('matchMedia', (q: string) => ({ matches: reduced && q.includes('reduce') }));
    expect(scrubBack('left', vi.fn(), setup('ios').doc), 'the scrub Android uses stays behind Animations').toEqual(motion ? expect.anything() : undefined);
    const s = setup('ios');
    const update = vi.fn();
    const scrub = scrubEdgeBack('left', update, s.doc)!;
    expect(scrub).toBeDefined();
    expect(s.types()).toEqual(['back-from-left']);
    await tick();
    expect(update).toHaveBeenCalledTimes(1);
    scrub.progress(0.5);
    expect([s.old.state, s.neu.state]).toEqual(['paused', 'paused']);
    expect(s.old.currentTime).toBeCloseTo(150); // the pop at the finger: half of it
    scrub.commit();
    // the 150 ms left are played in about a millisecond, not the 250 ms of a release with motion on
    expect(s.old.playbackRate).toBeCloseTo(150);
    expect(s.old.state).toBe('running');
    // and a cancel goes back at once
    const c = setup('ios');
    const back = scrubEdgeBack('left', vi.fn(), c.doc)!;
    await tick();
    back.progress(0.3);
    back.cancel(() => c.log.push('restore'));
    expect(c.old.playbackRate).toBeCloseTo(-90);
  });

test('the_iphone_edge_swipe_with_animations_on_ends_at_the_usual_pace', async () => {
  vi.stubGlobal('matchMedia', () => ({ matches: false }));
  const s = setup('ios');
  const scrub = scrubEdgeBack('left', vi.fn(), s.doc)!;
  await tick();
  scrub.progress(0.5);
  scrub.commit();
  expect(s.old.playbackRate).toBe(1); // 150 ms left fits in UIKit's 250: its own pace
});

test('the_iphone_edge_swipe_commits_past_half_or_on_a_flick', () => {
  expect(edgeBackRelease(200, 390, 0)).toBe('commit');
  expect(edgeBackRelease(120, 390, 0)).toBe('cancel');
  expect(edgeBackRelease(40, 390, 0.8)).toBe('commit');
  expect(edgeBackRelease(40, 390, -0.8)).toBe('cancel');
  expect(edgeBackProgress(195, 390)).toBe(0.5);
  expect(edgeBackProgress(-10, 390)).toBe(0);
});

const touch = (type: string, x: number, y = 300): Event => {
  const e = new Event(type, { cancelable: true, bubbles: true });
  Object.defineProperty(e, 'touches', { value: type === 'touchend' ? [] : [{ clientX: x, clientY: y }] });
  return e;
};

test('a_touch_from_the_left_edge_that_moves_right_is_back_and_reports_like_a_native_swipe', () => {
  const w = Object.assign(new EventTarget(), { innerWidth: 400 }) as unknown as Window;
  const seen: EdgeBackEvent[] = [];
  const clock = { t: 0, step: 100 };
  const stop = bindEdgeBack(w, (e) => seen.push(e), () => (clock.t += clock.step));
  w.dispatchEvent(touch('touchstart', 10));
  const move = touch('touchmove', 30);
  w.dispatchEvent(move);
  expect(move.defaultPrevented).toBe(true); // the page follows the finger, not a scroll
  w.dispatchEvent(touch('touchmove', 250));
  w.dispatchEvent(touch('touchend', 250));
  expect(seen.map((e) => e.phase)).toEqual(['start', 'progress', 'progress', 'commit']);
  expect(seen[2]).toEqual({ phase: 'progress', edge: 'left', progress: 0.6 });
  // a short slow drag settles back
  seen.length = 0;
  clock.step = 400;
  w.dispatchEvent(touch('touchstart', 5));
  w.dispatchEvent(touch('touchmove', 60));
  w.dispatchEvent(touch('touchend', 60));
  expect(seen.map((e) => e.phase)).toEqual(['start', 'progress', 'cancel']);
  // away from the edge, or a vertical scroll from it: not Back, nothing prevented
  seen.length = 0;
  w.dispatchEvent(touch('touchstart', 100));
  w.dispatchEvent(touch('touchmove', 300));
  w.dispatchEvent(touch('touchstart', 10, 300));
  const scroll = touch('touchmove', 14, 200);
  w.dispatchEvent(scroll);
  w.dispatchEvent(touch('touchmove', 200, 200));
  expect(seen).toEqual([]);
  expect(scroll.defaultPrevented).toBe(false);
  stop();
  w.dispatchEvent(touch('touchstart', 10));
  w.dispatchEvent(touch('touchmove', 200));
  expect(seen).toEqual([]);
});

test('the_swipe_keeps_its_touch_once_back_takes_the_page_it_started_on_out_of_the_document', () => {
  const page = document.createElement('div');
  document.body.append(page);
  const seen: string[] = [];
  const stop = bindEdgeBack(window, (e) => seen.push(e.phase), () => 0);
  Object.defineProperty(window, 'innerWidth', { value: 400, configurable: true });
  page.dispatchEvent(touch('touchstart', 8));
  page.dispatchEvent(touch('touchmove', 40));
  page.remove(); // Back ran: the task page is gone, its touches no longer reach the window
  page.dispatchEvent(touch('touchmove', 260));
  page.dispatchEvent(touch('touchend', 260));
  expect(seen).toEqual(['start', 'progress', 'progress', 'commit']);
  stop();
});
