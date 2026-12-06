// The system bars get the page's background and whether it reads dark (bars.ts, R1-17).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { alphaOf, barsFor, barsWith, darkColour, followBars, rgbOf, underScrim } from '../src/bars.ts';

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
  const el = { hasAttribute: () => false } as unknown as Element; // no scrim up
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

// R2-19: the scrim stopped under the status bar (white over a grey page): while a sheet or dialog is up the bars get
// the page's colour through the scrim, and the native side doesn't keep it for the next start.
test('under_a_scrim_the_bars_get_the_page_dimmed_and_it_is_not_kept', () => {
  assert.equal(alphaOf('rgba(0, 0, 0, 0.32)'), 0.32);
  assert.equal(alphaOf('rgb(1, 2, 3)'), 1);
  assert.equal(alphaOf('rgb(0 0 0 / 50%)'), 0.5);
  assert.deepEqual(underScrim([255, 255, 255], 'rgba(0, 0, 0, 0.32)'), [173, 173, 173]);
  assert.deepEqual(underScrim([255, 255, 255], 'transparent'), [255, 255, 255]);
  const page = { color: 'rgb(255, 255, 255)', dark: false };
  assert.equal(barsWith(page, undefined), page, 'no scrim: the page as it is, kept');
  assert.deepEqual(barsWith(page, 'rgba(0, 0, 0, 0.32)'), { color: 'rgb(173, 173, 173)', dark: false, keep: false });
  assert.deepEqual(barsWith({ color: 'rgb(20, 20, 20)', dark: true }, 'rgba(0, 0, 0, 0.32)'), { color: 'rgb(14, 14, 14)', dark: true, keep: false });
});

// the mark comes before the sheet's backdrop is in the page: the colour is the look's --scrim, read from <html>
test('a_scrim_mark_dims_the_bars_at_once_from_the_looks_token_and_its_end_puts_them_back', () => {
  let observed: (() => void) | undefined;
  (globalThis as { MutationObserver?: unknown }).MutationObserver = class {
    constructor(fn: () => void) {
      observed = fn;
    }
    observe(): void {}
    disconnect(): void {}
  };
  let marked = false;
  const body = { hasAttribute: (a: string) => a === 'data-scrim' && marked } as unknown as Element;
  const html = {} as Element;
  const sent: string[] = [];
  const w = {
    document: { body, documentElement: html, querySelector: () => null } as unknown as Document,
    getComputedStyle: (el: Element) => ({ backgroundColor: el === body ? 'rgb(255, 255, 255)' : 'rgba(0, 0, 0, 0)', getPropertyValue: (n: string) => (n === '--scrim' ? ' rgba(0, 0, 0, 0.32)' : '') }),
    requestAnimationFrame: (fn: () => void) => (fn(), 0),
  };
  const stop = followBars(w, (b) => sent.push(`${b.color}|${b.keep ?? true}`));
  marked = true;
  observed?.();
  marked = false;
  observed?.();
  assert.deepEqual(sent, ['rgb(255, 255, 255)|true', 'rgb(173, 173, 173)|false', 'rgb(255, 255, 255)|true']);
  stop();
});
