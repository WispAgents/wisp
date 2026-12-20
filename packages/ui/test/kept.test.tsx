// Kept (layout/Kept.tsx): made the first time it's shown, kept hidden after, and says so through useShown.
import { afterEach, expect, test } from 'vitest';
import { render } from 'solid-js/web';
import { createSignal, onCleanup } from 'solid-js';
import { Kept, useShown } from '../src/layout/Kept.tsx';

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.innerHTML = '';
});

test('a Kept pane is made on first show, kept (hidden) after, and knows when it shows', () => {
  const [on, setOn] = createSignal(false);
  let made = 0;
  let gone = 0;
  const seen: boolean[] = [];
  function Pane() {
    made += 1;
    onCleanup(() => (gone += 1));
    const shown = useShown();
    return <p>{(seen.push(shown()), shown() ? 'shown' : 'hidden')}</p>;
  }
  const host = document.createElement('div');
  document.body.append(host);
  dispose = render(() => <Kept shown={on()}><Pane /></Kept>, host);
  // never shown: never made
  expect(made).toBe(0);
  expect(host.querySelector('[data-kit="kept"]')).toBeNull();
  setOn(true);
  const box = host.querySelector<HTMLElement>('[data-kit="kept"]');
  expect(made).toBe(1);
  expect(box?.hasAttribute('data-off')).toBe(false);
  // another tab: the same pane, hidden and out of the keys' reach
  setOn(false);
  expect(made).toBe(1);
  expect(gone).toBe(0);
  expect(box?.hasAttribute('data-off')).toBe(true);
  expect(host.textContent).toBe('hidden');
  // back: the same pane, not made again
  setOn(true);
  expect(made).toBe(1);
  expect(host.querySelector('[data-kit="kept"]')).toBe(box);
  expect(host.textContent).toBe('shown');
});

test('outside a Kept, useShown is always true', () => {
  let shown: boolean | undefined;
  function Pane() {
    shown = useShown()();
    return null;
  }
  const host = document.createElement('div');
  document.body.append(host);
  dispose = render(() => <Pane />, host);
  expect(shown).toBe(true);
});
