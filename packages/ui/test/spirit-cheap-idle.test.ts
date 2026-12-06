// R2-06: three crew faces on screen cost ~1.1k CPU ticks per 10 s on the Android emulator (9–20 with their animations
// paused): breathe and blink were endless keyframes on SVG parts, each repainting the face every frame. Idle and asleep
// now breathe on the svg itself (a compositor transform) and blink for 0.24 s when one shared timer says so.
/// <reference types="vite/client" />
import CREW from '../src/css/crew.css?raw';
import HOME from '../src/css/home.css?raw';
import { expect, test } from 'vitest';
import { BLINK_MS, blinkTick } from '../src/core/on-screen.ts';

test('idle_and_asleep_spirits_breathe_on_the_svg_itself_and_no_part_runs_an_endless_blink', () => {
  for (const [css, attr] of [[CREW, 'mood'], [HOME, 'state']] as const) {
    expect(css).toContain(`[data-kit='spirit'][data-${attr}='idle'] { animation:`);
    expect(css).toContain(`[data-kit='spirit'][data-${attr}='sleep'] { animation:`);
    expect(css).not.toMatch(/='idle'\] \[data-kit='spirit-float'\] \{ animation/);
    expect(css).not.toMatch(/spirit-eyes'\] \{ animation: [^;]*infinite/);
    expect(css).not.toMatch(/^\s*\[data-kit='spirit-halo'\] \{ animation/m); // the halo bobs only when it's working or asking
    expect(css).toContain(`[data-blink]:not([data-${attr}='sleep']) [data-kit='spirit-eyes'] { animation:`);
  }
});

test('a_list_or_card_sized_face_only_blinks', () => {
  for (const size of ['xs', 'sm', 'row', 'card']) expect(CREW).toContain(`[data-kit='face'][data-size='${size}'] > [data-kit='spirit']`);
  expect(CREW).toContain("[data-kit='face'][data-size='card'] > [data-kit='spirit'] { animation: none; }");
});

test('the_blink_timer_blinks_each_spirit_on_screen_at_its_own_moment_every_few_seconds', () => {
  const a = { id: 'a' } as unknown as Element;
  const b = { id: 'b' } as unknown as Element;
  const next = new WeakMap<Element, number>();
  const onScreen = new Set([a]);
  let r = 0.5;
  const random = (): number => r;
  // the first look only gives each one its moment (they don't all blink together)
  expect(blinkTick([a, b], (e) => onScreen.has(e), next, 0, random)).toEqual([]);
  expect(next.get(a)).toBe(BLINK_MS[1] * 0.5);
  expect(blinkTick([a, b], (e) => onScreen.has(e), next, 3_000, random)).toEqual([]);
  const at = BLINK_MS[1] * 0.5;
  expect(blinkTick([a, b], (e) => onScreen.has(e), next, at, random), 'b is off screen: no blink').toEqual([a]);
  r = 0;
  expect(next.get(a)).toBe(at + BLINK_MS[0] + 0.5 * (BLINK_MS[1] - BLINK_MS[0]));
  expect(blinkTick([a], () => true, next, at + 1_000, random), 'not again until its next moment').toEqual([]);
});
