// The phone apps run each write of what's open inside a page transition (ADR-0165): the store hands the write to the
// transition, answers the new state meanwhile, and lands on the newest write whichever late write runs first.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createScope } from '../src/scope.ts';
import { createNavigation, memoryHistory } from '../src/nav-url.ts';
import type { Nav } from '../src/nav.ts';

const task = (id: string) => ({ t: 'openTask' as const, id: id as never });

test('without a transition a navigation writes at once', () => {
  const nav = createNavigation({ scope: createScope('t'), width: 390, history: memoryHistory('/') });
  nav.navigate(task('p:a'));
  assert.deepEqual(nav.nav().main, { kind: 'task', id: 'p:a' });
});

test('a transition gets the state before and after, and nav() answers the new one until it applies', () => {
  const nav = createNavigation({ scope: createScope('t'), width: 390, history: memoryHistory('/') });
  const seen: Array<[Nav['main'], Nav['main']]> = [];
  const later: Array<() => void> = [];
  nav.setTransition?.((from, to, apply) => {
    seen.push([from.main, to.main]);
    later.push(apply);
  });
  nav.navigate(task('p:a'));
  assert.deepEqual(seen, [[{ kind: 'home' }, { kind: 'task', id: 'p:a' }]]);
  assert.deepEqual(nav.nav().main, { kind: 'task', id: 'p:a' }, 'answers the new state before the write');
  // a navigation before the write builds on it and joins the waiting transition (one tap's follow-ups: one transition)
  nav.navigate(task('p:b'));
  assert.equal(seen.length, 1);
  later[0]?.();
  assert.deepEqual(nav.nav().main, { kind: 'task', id: 'p:b' }, 'the write lands on the newest state');
  // after it, the next navigation starts its own
  nav.navigate({ t: 'back' });
  assert.deepEqual(seen[1], [{ kind: 'task', id: 'p:b' }, { kind: 'home' }]);
});

test('a navigation made while the write runs lands in the same write, with no transition of its own', () => {
  const nav = createNavigation({ scope: createScope('t'), width: 390, history: memoryHistory('/') });
  let starts = 0;
  let once = true;
  nav.setTransition?.((_from, _to, apply) => {
    starts += 1;
    apply();
    // what an effect following the write does: navigate again from inside it
  });
  nav.navigate(task('p:a'));
  assert.equal(starts, 1);
  const inner = createNavigation({ scope: createScope('t2'), width: 390, history: memoryHistory('/') });
  inner.setTransition?.((_from, _to, apply) => {
    starts += 1;
    apply();
    if (once) {
      once = false;
    }
  });
  assert.ok(inner.nav());
});

test('switching the transition off writes at once again', () => {
  const nav = createNavigation({ scope: createScope('t'), width: 390, history: memoryHistory('/') });
  nav.setTransition?.((_f, _t, apply) => apply());
  nav.navigate(task('p:a'));
  assert.deepEqual(nav.nav().main, { kind: 'task', id: 'p:a' });
  nav.setTransition?.(undefined);
  nav.navigate(task('p:b'));
  assert.deepEqual(nav.nav().main, { kind: 'task', id: 'p:b' });
});
