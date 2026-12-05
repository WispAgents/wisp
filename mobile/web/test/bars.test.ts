// The system bars get the page's background and whether it reads dark (bars.ts, R1-17).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { barsFor, darkColour, followBars, rgbOf } from '../src/bars.ts';

test('the computed background reads as a colour; transparent and keywords do not', () => {
  assert.deepEqual(rgbOf('rgb(17, 17, 17)'), [17, 17, 17]);
  assert.deepEqual(rgbOf('rgba(255, 255, 255, 1)'), [255, 255, 255]);
  assert.deepEqual(rgbOf('rgb(10 11 12 / 0.5)'), [10, 11, 12]);
  assert.deepEqual(rgbOf('#1C1B1F'), [0x1c, 0x1b, 0x1f]);
  assert.equal(rgbOf('rgba(0, 0, 0, 0)'), undefined);
  assert.equal(rgbOf('transparent'), undefined);
});

test('dark backgrounds get light icons, light ones dark icons', () => {
  assert.equal(darkColour([17, 17, 17]), true);
  assert.equal(darkColour([0x1c, 0x1b, 0x1f]), true);
  assert.equal(darkColour([255, 255, 255]), false);
  assert.equal(darkColour([0xf2, 0xf2, 0xf7]), false); // iOS grouped grey
});

test('the body paints the bars, else <html>; neither: nothing is sent', () => {
  assert.deepEqual(barsFor('rgb(17, 17, 17)', 'rgb(255, 255, 255)'), { color: 'rgb(17, 17, 17)', dark: true });
  assert.deepEqual(barsFor('rgba(0, 0, 0, 0)', 'rgb(255, 255, 255)'), { color: 'rgb(255, 255, 255)', dark: false });
  assert.equal(barsFor('rgba(0, 0, 0, 0)', 'transparent'), undefined);
});

test('a flip of the phone mode says the colours again even when unchanged', () => {
  (globalThis as { MutationObserver?: unknown }).MutationObserver ??= class {
    observe(): void {}
    disconnect(): void {}
  };
  let flip: (() => void) | undefined;
  const sent: string[] = [];
  const el = {} as Element;
  const w = {
    document: { body: el, documentElement: el } as unknown as Document,
    getComputedStyle: () => ({ backgroundColor: 'rgb(17, 17, 17)' }),
    matchMedia: () => ({ addEventListener: (_t: 'change', fn: () => void) => void (flip = fn), removeEventListener: () => undefined }),
    requestAnimationFrame: (fn: () => void) => (fn(), 0),
  };
  const stop = followBars(w, (b) => sent.push(`${b.color}|${b.dark}`));
  flip?.();
  assert.deepEqual(sent, ['rgb(17, 17, 17)|true', 'rgb(17, 17, 17)|true'], 'wisp set to Dark on a phone gone light: said again');
  stop();
});
