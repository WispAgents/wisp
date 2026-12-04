// The task head's Changes +n −n comes off the task's row (`summary.changed`, counted by wisp.ship on the server), so it
// shows with the row: no read of the page's own to wait for (it took about a second after a turn ended). Audit F setup
// F2 still holds: a new task with no worktree yet has no figures and nothing to throw.
import { expect, test } from 'vitest';
import { changedOf, worktreePath } from '../src/frame/change-where.ts';

const wt = { path: '/w/t1', baseRef: 'origin/main' };
const row = (changed: unknown) => ({ summary: { changed }, body: { ext: { 'wisp.worktrees': wt } } });

test('the_heads_changes_figures_are_the_rows_with_no_read_of_their_own', () => {
  expect(changedOf(row({ files: 2, plus: 5, minus: 1 }))).toEqual({ files: 2, plus: 5, minus: 1 });
  // the older place of the worktree on the row
  expect(changedOf({ summary: { worktree: { cwd: '/w/t2' }, changed: { files: 1, plus: 1, minus: 0 } } })).toEqual({ files: 1, plus: 1, minus: 0 });
});

test('no_worktree_nothing_changed_or_a_bad_value_is_no_figures_audit_f_setup_f2', () => {
  const none = { files: 0, plus: 0, minus: 0 };
  expect(changedOf(undefined)).toEqual(none);
  // a new task, no worktree yet: none, even with a stale count on it
  expect(changedOf({ summary: { changed: { files: 3, plus: 1, minus: 1 } }, body: { cwd: '/repo' } })).toEqual(none);
  expect(changedOf(row(undefined))).toEqual(none);
  expect(changedOf(row(null))).toEqual(none);
  expect(changedOf(row({ files: 0, plus: 4, minus: 0 }))).toEqual(none);
  expect(changedOf(row({ files: '2', plus: -1 }))).toEqual(none);
  expect(changedOf(row({ files: 2, plus: -1, minus: Number.NaN }))).toEqual({ files: 2, plus: 0, minus: 0 });
  expect(worktreePath(row(undefined))).toBe('/w/t1');
});
