// A `stuff` card's Launch in an answer opens the thing on My Stuff's page, not just the page (arrival.ts).
import { createRoot, createSignal } from 'solid-js';
import { expect, test } from 'vitest';
import { OPEN_FRESH_MS, openNow, parsePageParams, useOpenOnArrival } from '../src/arrival.ts';

test('the page params: an entity key and when it was asked; anything else is the page as it was', () => {
  expect(parsePageParams({ open: 'p1:st1', at: 5 })).toEqual({ open: 'p1:st1', at: 5 });
  expect(parsePageParams(null)).toBeNull();
  expect(parsePageParams({})).toBeNull();
  expect(parsePageParams({ open: '', at: 5 })).toBeNull();
  expect(parsePageParams({ open: 'p1:st1' })).toBeNull();
});

test('opens only while fresh: a reload of that page later opens nothing', () => {
  const p = { open: 'p1:st1', at: 1000 };
  expect(openNow(p, 1000)).toBe('p1:st1');
  expect(openNow(p, 1000 + OPEN_FRESH_MS - 1)).toBe('p1:st1');
  expect(openNow(p, 1000 + OPEN_FRESH_MS)).toBeUndefined();
  expect(openNow(p, 999)).toBeUndefined();
  expect(openNow(null, 1000)).toBeUndefined();
});

test('waits for the row, then opens it once', () => {
  const opened: string[] = [];
  const [rows, setRows] = createSignal<{ key: string }[]>([]);
  const dispose = createRoot((d) => {
    useOpenOnArrival({ open: 'p1:st2', at: Date.now() }, rows, (e) => opened.push(e.key));
    return d;
  });
  expect(opened).toEqual([]);
  setRows([{ key: 'p1:st1' }]);
  expect(opened).toEqual([]);
  setRows([{ key: 'p1:st1' }, { key: 'p1:st2' }]);
  setRows([{ key: 'p1:st2' }]);
  expect(opened).toEqual(['p1:st2']);
  dispose();
});
