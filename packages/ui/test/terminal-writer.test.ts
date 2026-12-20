// slicedWriter (terminal/writer.ts): a replay parsed in slices leaves the screen exactly as one write did, in order, and
// a slice never ends between a surrogate pair's halves.
import { expect, test } from 'vitest';
import { Screen } from '../src/terminal/screen.ts';
import { rowText } from '../src/terminal/cells.ts';
import { cutAt, slicedWriter } from '../src/terminal/writer.ts';

// the whole screen and its scrollback, as text, plus where the cursor is
const text = (s: Screen): string => [...s.back, ...s.normal].map((r) => rowText(r)).join('\n') + `@${s.x},${s.y}`;
const OUT = [...Array(400).keys()]
  .map((i) => `\x1b[1;3${i % 8}mline ${i}\x1b[0m 😀 é \x1b]0;title ${i}\x07${'x'.repeat(i % 50)}\r\n`)
  .join('');

/** runs what the writer puts off, in order, at once (a test's "later") */
function manual(): { later: (run: () => void) => () => void; flush: () => number } {
  const q: (() => void)[] = [];
  return {
    later: (run) => (q.push(run), () => q.splice(q.indexOf(run) >>> 0, 1)),
    flush: () => {
      let n = 0;
      while (q.length) (q.shift() as () => void)(), (n += 1);
      return n;
    },
  };
}

test('every slice size leaves the screen as one write does, with escapes and surrogates cut across slices', () => {
  const whole = new Screen(80, 24);
  whole.write(OUT);
  for (const slice of [1, 2, 3, 7, 64, 1000, 4096]) {
    const sc = new Screen(80, 24);
    let t = 0;
    const m = manual();
    // each slice "takes" 1 ms: a 3 ms budget is three slices a task
    const w = slicedWriter(sc, { slice, budgetMs: 3, later: m.later, now: () => (t += 1) });
    w.write(OUT);
    m.flush();
    expect(text(sc), `slice ${slice}`).toBe(text(whole));
  }
});

test('a small write with nothing queued goes in at once; one queued behind a replay waits its turn', () => {
  const sc = new Screen(40, 5);
  const m = manual();
  let t = 0;
  const w = slicedWriter(sc, { slice: 8, budgetMs: 2, later: m.later, now: () => (t += 1) });
  w.write('hi');
  expect(text(sc)).toContain('hi');
  w.write('\r\n' + 'a'.repeat(30));
  w.write('\r\nAFTER');
  // the replay isn't all in yet, and what came after it isn't either
  expect(text(sc)).not.toContain('AFTER');
  expect(m.flush()).toBeGreaterThan(0);
  expect(text(sc)).toContain('a'.repeat(30));
  expect(text(sc)).toContain('AFTER');
});

test('clear drops what is queued (a new hello); dispose stops for good', () => {
  const sc = new Screen(40, 5);
  const m = manual();
  let t = 0;
  const w = slicedWriter(sc, { slice: 4, budgetMs: 1, later: m.later, now: () => (t += 1) });
  w.write('0123456789OLD');
  w.clear();
  m.flush();
  expect(text(sc)).not.toContain('OLD');
  w.dispose();
  w.write('NEW');
  expect(text(sc)).not.toContain('NEW');
});

test('a cut never splits a surrogate pair', () => {
  const s = 'ab😀cd';
  expect(cutAt(s, 3)).toBe(2);
  expect(cutAt(s, 4)).toBe(4);
  expect(cutAt(s, 99)).toBe(s.length);
  // a slice from the pair's first half: the pair whole, never an empty slice
  expect(cutAt(s, 3, 2)).toBe(4);
});

test('the screen is muted while a replay is queued: one notice when it is all in, none for half of it', () => {
  const sc = new Screen(40, 5);
  let notices = 0;
  sc.watch(() => (notices += 1));
  const m = manual();
  let t = 0;
  const w = slicedWriter(sc, { slice: 4, budgetMs: 2, later: m.later, now: () => (t += 1) });
  w.write('0123456789abcdefghij');
  expect(notices).toBe(0);
  m.flush();
  expect(notices).toBe(1);
  // a small write after: at once, noticed at once
  w.write('k');
  expect(notices).toBe(2);
});
