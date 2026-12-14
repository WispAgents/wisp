// wisp's own voice (ADR-0220): the words typed into the box as they're said, each new guess of the whole dictation
// replacing the last; typed over, what's there stays and only later words go in at the caret. The mic's audio as
// 16 kHz s16le pieces, in order, joined while one POST is in flight.
import { expect, test } from 'vitest';
import { LiveWords, skipTo } from '../src/frame/dictate-run.ts';
import { levelOf, Outbox, toPcm16 } from '../src/frame/dictate-wisp.ts';

/** A box: its text, set by the words; the caret where a test puts it. */
function box(text: string, caret = text.length) {
  const el = { selectionStart: caret, selectionEnd: caret } as HTMLTextAreaElement;
  const b = {
    v: text,
    text: () => b.v,
    set: (v: string) => void (b.v = v),
    el: () => el,
    caret: (at: number) => ((el.selectionStart = at), (el.selectionEnd = at)),
  };
  return b;
}

test('each guess replaces the last where the caret was, a space from the words around it', () => {
  const b = box('Please  and thanks', 7);
  const live = new LiveWords(b, b.v, { from: 7, to: 7 });
  live.type('Fix the');
  expect(b.v).toBe('Please Fix the and thanks');
  live.type('Fix the law.');
  expect(b.v).toBe('Please Fix the law. and thanks');
  const s = live.type('Fix the login page.');
  expect(b.v).toBe('Please Fix the login page. and thanks');
  expect(b.v.slice(0, s.caret)).toBe('Please Fix the login page.');
  expect(live.intact).toBe(true);
});

test('a caret inside a word moves to its end: what is said never splits it', () => {
  const b = box('in dark mode', 5);
  new LiveWords(b, b.v, { from: 5, to: 5 }).type('and light');
  expect(b.v).toBe('in dark and light mode');
});

test('typed over while it listens: the words shown stay as left, later ones go at the caret then', () => {
  const b = box('');
  const live = new LiveWords(b, b.v, { from: 0, to: 0 });
  live.type('Fix the login');
  // the user fixes a word and puts the caret at the start
  b.v = 'Fix the sign-in';
  b.caret(0);
  live.type('Fix the login page');
  expect(b.v).toBe('page Fix the sign-in');
  // the next guess revises the earlier words: those stay as the user left them
  live.type('Fix the logon page so');
  expect(b.v).toBe('page so Fix the sign-in');
  expect(live.intact).toBe(true);
});

test('a selection is replaced by the words', () => {
  const b = box('use the old one here', 8);
  new LiveWords(b, b.v, { from: 8, to: 15 }).type('new');
  expect(b.v).toBe('use the new here');
});

test('the mic at 48 kHz becomes 16 kHz s16, each sample the mean of its span', () => {
  const input = new Float32Array(48).fill(0.5);
  input.set([1, 1, 1], 0);
  input.set([-1, -1, -1], 3);
  const out = toPcm16(input, 48_000);
  expect(out.length).toBe(16);
  expect(out[0]).toBe(0x7fff);
  expect(out[1]).toBe(-0x8000);
  expect(out[2]).toBe(Math.trunc(0.5 * 0x7fff));
  expect(toPcm16(new Float32Array([2, -2]), 16_000)).toEqual(new Int16Array([0x7fff, -0x8000]));
});

test('loudness: silence is 0, full scale is 1', () => {
  expect(levelOf(new Int16Array(160))).toBe(0);
  expect(levelOf(new Int16Array(160).fill(32_767))).toBe(1);
});

test('the outbox keeps the audio in order and joins pieces up to a cap', () => {
  const o = new Outbox();
  o.push(new Int16Array([1, 2, 3]));
  o.push(new Int16Array([]));
  o.push(new Int16Array([4, 5]));
  expect(o.size).toBe(5);
  expect([...(o.take(4) ?? [])]).toEqual([1, 2, 3, 4]);
  o.push(new Int16Array([6]));
  expect([...(o.take(10) ?? [])]).toEqual([5, 6]);
  expect(o.take(10)).toBeUndefined();
  expect(o.size).toBe(0);
});

test('typed over, a later guess that merges or splits the shown words goes on after the last one shown', () => {
  const w = (t: string): string[] => t.split(' ');
  // "log in page" became "login page so": only "so" is new
  expect(skipTo(w('Fix the log in page'), w('Fix the login page so'))).toBe(4);
  // "login" split in two: still only what follows "page"
  expect(skipTo(w('Fix the login page'), w('Fix the log in page so'))).toBe(5);
  // punctuation and case don't hide the word
  expect(skipTo(w('the header'), w('the header. Then'))).toBe(2);
  // the last word itself changed: as many words as were shown
  expect(skipTo(w('open a pool'), w('open a pull request'))).toBe(3);
  expect(skipTo([], w('anything'))).toBe(0);
});
