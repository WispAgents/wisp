import { describe, expect, test } from 'vitest';
import { chatFold, stagedOf, VISIBLE_TURNS } from '../src/frame/chat-fold.ts';

const turns = Array.from({ length: 27 }, (_, i) => ({ id: `t${i}` }));

describe('stagedOf: a long task opens on its latest turn, the earlier shown ones built after it', () => {
  test('the latest first, then one more each step, from the end back', () => {
    const shown = chatFold(turns, undefined, false).shown;
    expect(shown).toHaveLength(VISIBLE_TURNS);
    expect(stagedOf(shown, 1).map((t) => t.id)).toEqual(['t26']);
    expect(stagedOf(shown, 3).map((t) => t.id)).toEqual(['t24', 't25', 't26']);
  });

  test('whole: the same array (no rebuild of the keyed list), past its length too', () => {
    const shown = chatFold(turns, undefined, false).shown;
    expect(stagedOf(shown, VISIBLE_TURNS)).toBe(shown);
    expect(stagedOf(shown, Number.POSITIVE_INFINITY)).toBe(shown);
  });

  test('never empty: a task with turns always shows its latest', () => {
    expect(stagedOf(turns, 0).map((t) => t.id)).toEqual(['t26']);
    expect(stagedOf([], 1)).toEqual([]);
  });
});
