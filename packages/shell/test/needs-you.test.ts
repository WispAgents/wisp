// QA round 1 #8, #9, #14: Home's Needs you, the project chips and the project switcher counted their own idea of "needs
// you" (every task not running or done), so a task saved for later, waiting on a follow-up or a subagent's run still
// counted there while the list had moved it; and a worktree run (its folder outside the project) belonged to no
// project, so "All 9" next to "wisp · 1 needs you". They now read the list's rules (shell-list model/sections.ts).
import { expect, test } from 'vitest';
import { asking, homeNeeds, needsYou, nextNeedsYou, projectOfRow, sectionOf, type ProjectView } from '../src/frame/rows-view.ts';
import { prWhyOf } from '../src/frame/pr-why.ts';
import type { SessionRow } from '../src/rows.ts';

const row = (o: Partial<SessionRow> & { sum?: Record<string, unknown>; ext?: Record<string, unknown> } = {}): SessionRow =>
  ({ id: 's', title: 's', state: 'review', agent: 'claude', archived: false, unread: false, created_at: 0, updated_at: 0, summary: { ...o.sum }, body: { ext: o.ext ?? {} }, ...o }) as SessionRow;

test('needs_you_reads_the_lists_rules', () => {
  expect(needsYou(row())).toBe(true);
  expect(needsYou(row({ state: 'waiting' }))).toBe(true);
  expect(needsYou(row({ state: 'running' }))).toBe(false);
  expect(needsYou(row({ state: 'done' }))).toBe(false);
  expect(needsYou(row({ archived: true }))).toBe(false);
  // saved for later: the server's `{at, by}`
  expect(needsYou(row({ sum: { forLater: { at: 1, by: 'you' } } }))).toBe(false);
  // a subagent's run sits under its lead
  expect(needsYou(row({ parent_id: 'lead' }))).toBe(false);
  // waiting on a follow-up: Scheduled
  expect(needsYou(row({ ext: { 'wisp.later': { later: [{ at: 5 }] } } }))).toBe(false);
  // …unless its report still wants you (asks, blocked, stopped short): Needs you, with its check-in ahead (owner, 2026-12-06)
  for (const sum of [{ asks: true }, { status: 'blocked' }, { halt: 'limit' }]) expect(needsYou(row({ sum, ext: { 'wisp.later': { later: [{ at: 5 }] } } }))).toBe(true);
  expect(needsYou(row({ sum: { asks: false, status: 'partial' }, ext: { 'wisp.later': { later: [{ at: 5 }] } } }))).toBe(false);
  // a reminder that came due does need you
  expect(needsYou(row({ sum: { reminder: true }, ext: { 'wisp.later': { later: [{ at: 5, remind: true }] } } }))).toBe(true);
  // a terminal task with its terminal open is being worked on
  expect(needsYou(row({ sum: { tui: true, term: true } }))).toBe(false);
  // as the list's isForLater: saved, but a reminder came due (or a turn waits to send): still needs you
  expect(needsYou(row({ sum: { forLater: { at: 1, by: 'you' }, reminder: true } }))).toBe(true);
  expect(needsYou(row({ sum: { forLater: { at: 1, by: 'you' }, pending: true } }))).toBe(true);
  // as the list's inTerm: only a finished one; one asking you does need you
  expect(needsYou(row({ state: 'waiting', sum: { tui: true, term: true } }))).toBe(true);
});

test('a_worktree_run_belongs_to_the_project_it_was_started_in', () => {
  const ps: ProjectView[] = [{ id: 'wisp', name: 'wisp', path: '/Users/me/wisp', color: 'slate' } as ProjectView];
  // its worktree's repo (wisp.worktrees' root), or the repo's name in the summary
  expect(projectOfRow(row({ sum: { cwd: '/Users/me/.wisp/worktrees/wisp-01a' }, ext: { 'wisp.worktrees': { root: '/Users/me/wisp', path: '/Users/me/.wisp/worktrees/wisp-01a' } } }), ps)?.id).toBe('wisp');
  expect(projectOfRow(row({ sum: { project: 'wisp', cwd: '/Users/me/.wisp/worktrees/wisp-01a' } }), ps)?.id).toBe('wisp');
  expect(projectOfRow(row({ sum: { project: null, cwd: '/Users/me/wisp/src' } }), ps)?.id).toBe('wisp');
  expect(projectOfRow(row({ sum: { project: 'gone', cwd: '/tmp/x' } }), ps)).toBeUndefined();
});

// Audit D #1 / E: a task asking through runtime.ask arrives as `state: "waiting"` with an empty `question`; Home's
// five left it out (sorted by time only) while the sidebar listed it first. v1 split.js paintHome: groups().needs.
test('a_task_asking_through_runtime_ask_counts_as_asking_and_comes_first_on_home', () => {
  const ask = row({ id: 'ask1', state: 'waiting', updated_at: 1, sum: { question: '', approval: false } });
  expect(asking(ask)).toBe(true);
  expect(asking(row({ id: 'r', sum: { approval: true } }))).toBe(true);
  expect(asking(row({ id: 'r' }))).toBe(false);
  const fillers = [2, 3, 4, 5, 6, 7].map((n) => row({ id: `f${n}`, updated_at: n }));
  const ids = homeNeeds([...fillers, ask]).map((s) => s.id);
  expect(ids.slice(0, 2)).toEqual(['ask1', 'f7']);
});

// Audit final2 doc6: every review row with an open PR was out of Needs you, even one whose checks failed, that
// conflicted, had changes requested or an unread report. Only a quiet one waits in Shipping.
test('a_shipped_row_needs_you_only_when_its_pr_wants_you', () => {
  const pr = (o: Record<string, unknown> = {}): SessionRow => row({ sum: { pr: { state: 'OPEN', checks: { pass: 3, fail: 0, pending: 0 }, ...o } } });
  expect(needsYou(pr())).toBe(false);
  expect(needsYou(row({ sum: { pr: { state: 'OPEN', checks: { fail: 1 } } } }))).toBe(true);
  expect(needsYou(pr({ conflict: true }))).toBe(true);
  expect(needsYou(pr({ review: 'CHANGES_REQUESTED' }))).toBe(true);
  expect(needsYou({ ...pr(), unread: true })).toBe(true);
  expect(needsYou(row({ sum: { shipping: { step: 'push' } } }))).toBe(false);
});

// Audit final2 new1: a failed task counted in the list's Needs you but not on Home, the chips or the switcher.
test('a_failed_task_needs_you', () => {
  expect(needsYou(row({ state: 'error' }))).toBe(true);
  expect(needsYou(row({ state: 'error', archived: true }))).toBe(false);
  expect(needsYou(row({ state: 'error', parent_id: 'lead' }))).toBe(false);
  expect(needsYou(row({ state: 'error', sum: { forLater: { at: 1, by: 'you' } } }))).toBe(false);
  expect(homeNeeds([row({ id: 'e', state: 'error' }), row({ id: 'r', state: 'running' })]).map((s) => s.id)).toEqual(['e']);
});

// Audit final2 doc10: after Mark done the next task was anything not running or done, so it jumped to a task in
// Shipping, saved for later or scheduled; and the Sidebar listed a shipped task under Needs you while its chips didn't
// count it.
test('leaving_a_task_skips_shipping_saved_and_scheduled_ones', () => {
  const rows = [
    row({ id: 'local:real', updated_at: 10 }),
    row({ id: 'local:older', updated_at: 5 }),
    row({ id: 'local:shipped', updated_at: 50, sum: { pr: { state: 'OPEN', checks: { pass: 1, fail: 0 } } } }),
    row({ id: 'local:later', updated_at: 40, sum: { forLater: { at: 1, by: 'you' } } }),
    row({ id: 'local:sched', updated_at: 30, ext: { 'wisp.later': { later: [{ at: 5 }] } } }),
    row({ id: 'local:left', updated_at: 60 }),
  ];
  expect(nextNeedsYou(rows, 'local:left', [])).toBe('local:real');
});

test('a_quiet_shipped_row_sits_in_shipping_and_a_loud_one_in_needs_you', () => {
  expect(sectionOf(row({ sum: { pr: { state: 'OPEN', checks: { pass: 2, fail: 0 } } } }))).toBe('waiting');
  expect(sectionOf(row({ ext: { 'wisp.later': { later: [{ at: 5 }] } } }))).toBe('waiting');
  expect(sectionOf(row({ sum: { pr: { state: 'OPEN', checks: { pass: 2, fail: 1 } } } }))).toBe('needs');
  expect(sectionOf(row())).toBe('needs');
  expect(sectionOf(row({ state: 'error' }))).toBe('needs');
});

// Owner, 2026-12-06 (Android, 1.0.0-alpha.30): Mark done turned the page blank. With All computers on, the rows come
// with bare ids from every computer; the next task that needs you was on the Mac while the one marked done was on the
// cloud box, and the page paired the Mac task's id with the cloud box: a key no row has, so a blank page.
test('the_next_task_after_mark_done_opens_on_its_own_computer_not_the_one_just_left', () => {
  const rows = [row({ id: 'left', updated_at: 60 }), row({ id: 'onmac', updated_at: 50 }), row({ id: 'oncloud', updated_at: 10 })];
  const keys = ['cloud:left', 'mac:onmac', 'cloud:oncloud'];
  expect(nextNeedsYou(rows, 'cloud:left', keys)).toBe('mac:onmac');
  // a row whose key already left memory: nothing to open (New task), never a key made up from the left task's computer
  expect(nextNeedsYou(rows, 'cloud:left', ['cloud:left', 'cloud:oncloud'])).toBeUndefined();
});

// Home said "Needs you 5 of 19" over a sidebar with far fewer: it counted every project while the list showed the
// picked one, pinned tasks (the list's Pinned) and each compare run (the list's one row). It reads the list's section now.
test('home_needs_you_counts_what_the_sidebars_needs_you_shows', () => {
  const ps: ProjectView[] = [
    { id: 'a', name: 'a', path: '/w/a', color: 'slate' } as ProjectView,
    { id: 'b', name: 'b', path: '/w/b', color: 'slate' } as ProjectView,
  ];
  const rows = [
    row({ id: 'inA', updated_at: 5, sum: { cwd: '/w/a' } }),
    row({ id: 'inB', updated_at: 4, sum: { cwd: '/w/b' } }),
    row({ id: 'alsoA', updated_at: 3, sum: { cwd: '/w/b', also: [{ projectId: 'a' }] } }),
    row({ id: 'pinned', updated_at: 9, sum: { cwd: '/w/a', pinned: true } }),
    row({ id: 'run1', updated_at: 7, sum: { cwd: '/w/a', groupId: 'g' } }),
    row({ id: 'run2', updated_at: 6, sum: { cwd: '/w/a', groupId: 'g' } }),
  ];
  expect(homeNeeds(rows).map((s) => s.id)).toEqual(['run1', 'inA', 'inB', 'alsoA']);
  expect(homeNeeds(rows, { ids: [], projects: ps }).map((s) => s.id)).toEqual(['run1', 'inA', 'inB', 'alsoA']);
  expect(homeNeeds(rows, { ids: ['a'], projects: ps }).map((s) => s.id)).toEqual(['run1', 'inA', 'alsoA']);
  expect(homeNeeds(rows, { ids: ['b'], projects: ps }).map((s) => s.id)).toEqual(['inB', 'alsoA']);
  // manual task order leads Home's Needs you too
  expect(homeNeeds(rows, undefined, ['alsoA', 'inB']).map((s) => s.id)).toEqual(['alsoA', 'inB', 'run1', 'inA']);
});

test('a_shipped_task_back_in_needs_you_says_why_on_home', () => {
  const t = (k: string): string => k;
  const pr = (o: Record<string, unknown> = {}): SessionRow => row({ sum: { pr: { state: 'OPEN', checks: { pass: 3, fail: 0, pending: 2 }, ...o } } });
  expect(prWhyOf(pr(), t), 'quiet: its state says Finished').toBeUndefined();
  expect(prWhyOf(pr({ conflict: true, checks: { fail: 1 } }), t)).toEqual({ label: 'shell.home.pr.conflicts', tone: 'bad' });
  expect(prWhyOf(pr({ checks: { fail: 2 } }), t)).toEqual({ label: 'shell.home.pr.failing', tone: 'bad' });
  expect(prWhyOf(pr({ review: 'CHANGES_REQUESTED' }), t)).toEqual({ label: 'shell.home.pr.changes', tone: 'warn' });
  expect(prWhyOf(pr({ state: 'MERGED', conflict: true }), t), 'a merged PR wants nothing').toBeUndefined();
  expect(prWhyOf({ ...pr({ conflict: true }), state: 'running' }, t), 'running: it says Working').toBeUndefined();
});

// owner, 2026-12-12: a task whose agent waits on an attached CI run (`wisp_run`) or a PR's checks is Scheduled, as in the list
test('a_task_waiting_on_its_run_isnt_home_needs_you', () => {
  const run = (o: Record<string, unknown> = {}) => ({ workflow: 'release', number: 232, attempt: 1, status: 'in_progress', wake: true, woke: 0, ...o });
  expect(needsYou(row({ unread: true, sum: { runs: [run()] } }))).toBe(false);
  expect(needsYou(row({ unread: true, sum: { waits: [{ number: 1510 }] } }))).toBe(false);
  expect(needsYou(row({ sum: { runs: [run()], asks: true } }))).toBe(true);
  expect(needsYou(row({ sum: { runs: [run({ status: 'completed', woke: 1 })] } }))).toBe(true);
  expect(needsYou(row({ sum: { runs: [run({ wake: false })] } }))).toBe(true);
});
