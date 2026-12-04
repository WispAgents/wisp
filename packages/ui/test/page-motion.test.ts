// ADR-0165: the kit runs a phone navigation's state write inside a view transition of its kind, or at once.
import { afterEach, expect, test, vi } from 'vitest';
import { moves, pageTransition } from '../src/motion/page-motion.ts';

const docOf = (look: string | null, start?: (o: { update: () => void; types: string[] }) => unknown) => {
  const el = document.createElement('html');
  if (look) el.setAttribute('data-platform', look);
  return { documentElement: el, ...(start && { startViewTransition: start }) } as unknown as Parameters<typeof pageTransition>[2];
};

afterEach(() => vi.unstubAllGlobals());

test('what_moves_on_each_look', () => {
  for (const k of ['forward', 'back', 'step-next', 'step-prev', 'tab'] as const) expect(moves('android', k)).toBe(true);
  expect(moves('ios', 'tab')).toBe(false); // UITabBarController switches at once
  expect(moves('ios', 'forward')).toBe(true);
  expect(moves('web', 'forward')).toBe(false);
  expect(moves('android', 'none')).toBe(false);
});

test('the_write_runs_at_once_in_the_browser_without_the_api_or_for_none', () => {
  const update = vi.fn();
  pageTransition('forward', update, docOf(null, () => ({})));
  pageTransition('forward', update, docOf('android'));
  pageTransition('none', update, docOf('android', () => { throw new Error('not started'); }));
  expect(update).toHaveBeenCalledTimes(3);
});

test('a_typed_transition_runs_the_write_once_with_its_kind', async () => {
  class ViewTransition {}
  Object.defineProperty(ViewTransition.prototype, 'types', { get: () => new Set() });
  vi.stubGlobal('ViewTransition', ViewTransition);
  const update = vi.fn();
  let seen: string[] = [];
  const settled = { ready: Promise.resolve(), finished: Promise.resolve(), updateCallbackDone: Promise.resolve() };
  pageTransition('step-prev', update, docOf('ios', (o) => {
    seen = o.types;
    o.update();
    o.update(); // the browser calls it once; a second call must not write twice
    return settled;
  }));
  expect(seen).toEqual(['step-prev']);
  expect(update).toHaveBeenCalledTimes(1);
  // a refused transition (it threw) still writes
  const refused = vi.fn();
  pageTransition('forward', refused, docOf('android', () => { throw new Error('InvalidStateError'); }));
  expect(refused).toHaveBeenCalledTimes(1);
  // a transition whose update never ran (skipped and rejected) writes when it settles
  const late = vi.fn();
  pageTransition('forward', late, docOf('android', () => ({ ready: Promise.reject(new Error('skip')), finished: Promise.reject(new Error('skip')), updateCallbackDone: Promise.reject(new Error('skip')) })));
  await Promise.resolve();
  await Promise.resolve();
  expect(late).toHaveBeenCalledTimes(1);
});
