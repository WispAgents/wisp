import { expect, test } from 'vitest';
import { foldedFrom } from '../src/frame/rows-view.ts';
import { VISIBLE_TURNS, chatFold } from '../src/frame/chat-fold.ts';

// F-page-44 (v1 turns.js renderBody: "a new turn would push the one being read behind Show earlier: it stays")
test('a_turn_landing_while_you_read_never_folds_away_the_turn_you_read', async () => {
  const turns = ['t1', 't2', 't3', 't4', 't5'].map((id) => ({ id }));
  // at the end: the last 3, the window slides as turns land
  expect(foldedFrom(turns, false, undefined).shown.map((t) => t.id)).toEqual(['t3', 't4', 't5']);
  // reading from t3 when t6 lands: t3 stays, the window grows
  const more = [...turns, { id: 't6' }];
  expect(foldedFrom(more, false, 't3')).toEqual({ hidden: 2, shown: more.slice(2) });
  // a `from` already inside the slid window, gone, or Show earlier open: as before
  expect(foldedFrom(more, false, 't5').shown.map((t) => t.id)).toEqual(['t4', 't5', 't6']);
  expect(foldedFrom(more, false, 'gone').hidden).toBe(3);
  expect(foldedFrom(more, true, 't3').hidden).toBe(0);
});

// A long task opened slowly in Chat mode: every turn it ever had was laid out. v1 turns.js: the latest VISIBLE_TURNS,
// the rest behind "Show N earlier turns"; none go to the ledger; the turn being read stays as turns land (F-page-44).
test('chat_mode_lays_out_the_latest_turns_and_the_rest_wait_behind_show_earlier', () => {
  const turns = Array.from({ length: 43 }, (_, i) => ({ id: `t${i}` }));
  const f = chatFold(turns, undefined, false);
  expect(f.shown.map((t) => t.id)).toEqual(turns.slice(-VISIBLE_TURNS).map((t) => t.id));
  expect(f.earlier).toBe(43 - VISIBLE_TURNS);
  expect(f.hidden).toBe(0);
  // Show earlier: every turn
  expect(chatFold(turns, undefined, true)).toEqual({ hidden: 0, shown: turns, earlier: 0 });
  // reading from the window's first turn when one lands: it stays, the window grows
  const more = [...turns, { id: 't43' }];
  expect(chatFold(more, 't35', false).shown[0]?.id).toBe('t35');
  // a short task: all of it, no button
  expect(chatFold(turns.slice(0, 9), undefined, false)).toEqual({ hidden: 0, shown: turns.slice(0, 9), earlier: 0 });
});
