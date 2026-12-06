// R2-06: every crew avatar's spirit breathed and blinked forever, the rows scrolled away included: ~30 infinite
// animations, ~130% CPU on an idle phone. A spirit's animations run only while it's on screen and the page is shown.
import { afterAll, beforeAll, expect, test, vi } from 'vitest';
import { createSignal, Show } from 'solid-js';
import { mount } from './helpers.tsx';
import { Spirit as CrewSpirit } from '../src/crew/Spirit.tsx';
import { Spirit as HomeSpirit } from '../src/home/Spirit.tsx';

/** A fake animation: what the page's CSS animations answer through the Web Animations API. */
class Anim {
  playState: 'running' | 'paused' = 'running';
  pause(): void {
    this.playState = 'paused';
  }
  play(): void {
    this.playState = 'running';
  }
}
const anims = new WeakMap<Element, Anim[]>();
const animsOf = (el: Element): Anim[] => {
  const known = anims.get(el);
  if (known) return known;
  const made = [new Anim(), new Anim()]; // breathe and blink
  anims.set(el, made);
  return made;
};

const observed = new Set<Element>();
let report: ((entries: { target: Element; isIntersecting: boolean }[]) => void) | undefined;
class FakeIO {
  constructor(cb: (entries: { target: Element; isIntersecting: boolean }[]) => void) {
    report = cb;
  }
  observe(el: Element): void {
    observed.add(el);
  }
  unobserve(el: Element): void {
    observed.delete(el);
  }
  disconnect(): void {}
}

let visibility: DocumentVisibilityState = 'visible';
beforeAll(() => {
  vi.stubGlobal('IntersectionObserver', FakeIO);
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => visibility });
  Object.defineProperty(Element.prototype, 'getAnimations', { configurable: true, value(this: Element) { return animsOf(this); } });
});
afterAll(() => vi.unstubAllGlobals());

const states = (el: Element): string[] => animsOf(el).map((a) => a.playState);

test('a_spirit_scrolled_off_screen_stops_and_goes_on_when_back', () => {
  mount(() => <CrewSpirit code="" seed="scout" />);
  const svg = document.querySelector('[data-kit="spirit"]');
  if (!svg) throw new Error('no spirit');
  expect(observed.has(svg)).toBe(true);
  report?.([{ target: svg, isIntersecting: false }]);
  expect(states(svg)).toEqual(['paused', 'paused']);
  report?.([{ target: svg, isIntersecting: true }]);
  expect(states(svg)).toEqual(['running', 'running']);
});

test('every_spirit_stops_while_the_page_is_hidden_and_only_the_seen_ones_go_on', () => {
  mount(() => (
    <>
      <HomeSpirit code="" seed="a" part="on.screen" />
      <HomeSpirit code="" seed="b" part="off.screen" />
    </>
  ));
  const on = document.querySelector('[data-part="on.screen"]');
  const off = document.querySelector('[data-part="off.screen"]');
  if (!on || !off) throw new Error('no spirits');
  report?.([
    { target: on, isIntersecting: true },
    { target: off, isIntersecting: false },
  ]);
  visibility = 'hidden';
  document.dispatchEvent(new Event('visibilitychange'));
  expect([states(on), states(off)]).toEqual([['paused', 'paused'], ['paused', 'paused']]);
  visibility = 'visible';
  document.dispatchEvent(new Event('visibilitychange'));
  expect([states(on), states(off)]).toEqual([['running', 'running'], ['paused', 'paused']]);
});

test('a_new_mood_off_screen_stays_still_and_a_removed_spirit_is_let_go', () => {
  const [mood, setMood] = createSignal<'idle' | 'live'>('idle');
  const [shown, setShown] = createSignal(true);
  mount(() => (
    <Show when={shown()}>
      <CrewSpirit code="" seed="c" mood={mood()} />
    </Show>
  ));
  const svg = [...document.querySelectorAll('[data-kit="spirit"][data-mood]')].at(-1);
  if (!svg) throw new Error('no spirit');
  report?.([{ target: svg, isIntersecting: false }]);
  for (const a of animsOf(svg)) a.play(); // the new mood's animations start running
  setMood('live');
  expect(states(svg)).toEqual(['paused', 'paused']);
  setShown(false);
  expect(observed.has(svg)).toBe(false);
});
