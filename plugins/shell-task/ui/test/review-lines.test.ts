// The Review page's lines, foot and Fix all (ADR-0225): the worst first, what's fine in one line, one next step.
import { expect, test } from 'vitest';
import type { PrPanel } from '../src/side/pr.ts';
import { broughtBack, dismissed, fixAllText, footOf, goneOf, lastTests, leftOf, lessGone, markOf, reviewLines, type FootInput } from '../src/side/review-lines.ts';
import type { ReviewSection } from '../src/side/review.ts';

const check = (name: string, state: string) => ({ name, state, ms: 72_000 });
const PR: PrPanel = { number: 812, url: 'u', title: 'Keep the retry', state: 'OPEN', base: 'main', checkList: [check('lint', 'pass'), check('unit', 'pass')] };
const SEC: ReviewSection = {
  review: { status: 'done', current: true, findings: [] },
  bugs: [{ severity: 'high', file: 'src/peers.ts', line: 88, text: 'the timer stays armed' }],
  unasked: [{ severity: 'low', file: 'src/util.ts', text: 'renamed a helper', unasked: true }],
};
const ids = (i: Parameters<typeof reviewLines>[0]): string[] => reviewLines(i).map((l) => l.id);
const foot = (o: Partial<FootInput>): string => {
  const f = footOf({ worktree: true, dirty: 0, ahead: 0, unpushed: 0, busy: false, canAsk: true, single: true, ...o });
  return f ? `${f.note.key.split('.').pop()}: ${f.acts.join(' ')}`.trim() : 'nothing';
};

test('the_worst_comes_first_and_what_is_fine_is_one_line_at_the_end', () => {
  const pr: PrPanel = { ...PR, conflict: true, checkList: [check('lint', 'pass'), check('clippy', 'fail'), check('rust', 'pending')] };
  expect(ids({ pr, review: SEC, stand: 'done', by: 'Codex', risk: { state: 'low' } })).toEqual(['conflict', 'check:/clippy', 'findings', 'running', 'ok']);
  const ok = reviewLines({ pr, risk: { state: 'low' } }).at(-1);
  expect(ok?.words).toEqual({ key: 'shell-task.review.checksPassed', vars: { count: 1 } });
  expect(ok?.detail).toEqual([{ key: 'shell-task.review.lowRisk' }]);
});

test('a_clean_pr_says_ready_and_nothing_else', () => {
  const [only, ...rest] = reviewLines({ pr: PR, stand: 'done', by: 'Codex', review: { ...SEC, bugs: [], unasked: [] } });
  expect(rest).toEqual([]);
  expect(only?.words.key).toBe('shell-task.pr.ready');
});

test('failing_checks_past_three_go_behind_one_line_and_the_rows_count_stands_until_the_list_comes', () => {
  const pr: PrPanel = { ...PR, checkList: ['a', 'b', 'c', 'd', 'e'].map((n) => check(n, 'fail')) };
  expect(reviewLines({ pr }).map((l) => [l.id, l.words.vars?.['count']])).toEqual([['check:/a', undefined], ['check:/b', undefined], ['check:/c', undefined], ['failing', 2]]);
  const { checkList: _none, ...row } = PR;
  const early = reviewLines({ pr: { ...row, checks: { fail: 2, pending: 1, pass: 3 } } });
  expect(early.map((l) => l.id)).toEqual(['failing', 'running', 'ok']);
  expect(early[0]?.more).toBeUndefined();
});

test('a_merged_or_closed_pr_says_so_and_asks_for_nothing', () => {
  expect(ids({ pr: { ...PR, state: 'MERGED', conflict: true, checkList: [check('x', 'fail')] }, stand: 'none' })).toEqual(['ok']);
  expect(leftOf({ pr: { ...PR, state: 'CLOSED', conflict: true } })).toBe(0);
});

test('before_a_pr_the_last_test_run_is_said', () => {
  expect(reviewLines({ tests: { passed: 48, failed: 0, command: 'npm test' } })[0]).toMatchObject({ tone: 'good', detail: ['npm test'] });
  expect(reviewLines({ tests: { passed: 40, failed: 8 } })[0]).toMatchObject({ tone: 'bad', words: { vars: { count: 8 } } });
  expect(reviewLines({})).toEqual([]);
});

test('the_foot_offers_the_one_next_step', () => {
  expect(foot({})).toBe('nothing');
  expect(foot({ dirty: 4 })).toBe('dirty: commit open');
  expect(foot({ dirty: 4, busy: true })).toBe('dirty: commit');
  expect(foot({ ahead: 2 })).toBe('ahead: open');
  // in the project's own folder the work may be the user's: neither is offered
  expect(foot({ dirty: 4, ahead: 1, worktree: false })).toBe('nothing');
  expect(foot({ pr: PR, dirty: 1 })).toBe('dirty: commit push');
  expect(foot({ pr: PR, unpushed: 1 })).toBe('unpushed: push');
  expect(foot({ pr: PR })).toBe('none: merge');
  expect(foot({ pr: PR, single: false })).toBe('none:');
  expect(foot({ pr: PR, review: SEC })).toBe('left: merge fixAll');
  expect(foot({ pr: PR, review: SEC, canAsk: false })).toBe('left: merge');
  // a failing check, a conflict, changes asked for: no Merge over them
  expect(foot({ pr: { ...PR, checkList: [check('x', 'fail')] } })).toBe('left: fixAll');
  expect(foot({ pr: { ...PR, conflict: true } })).toBe('left: fixAll');
  expect(foot({ pr: { ...PR, conflict: true }, fixing: true })).toBe('fixing:');
  expect(foot({ pr: { ...PR, reviewers: [{ author: 'lena', state: 'CHANGES_REQUESTED' }] } })).toBe('left: fixAll');
  expect(foot({ pr: { ...PR, checkList: [check('x', 'pending')] } })).toBe('running: merge');
  expect(foot({ pr: { ...PR, state: 'MERGED' }, ahead: 3 })).toBe('merged:');
  expect(foot({ pr: { ...PR, state: 'MERGED' }, dirty: 2 })).toBe('dirty: commit open');
});

test('fix_all_holds_every_part_with_each_checks_log', () => {
  const pr: PrPanel = { ...PR, conflict: true, checkList: [check('clippy', 'fail')], reviewers: [{ author: 'lena', state: 'CHANGES_REQUESTED' }], threads: [{ path: 'a.ts', line: 2, notes: [{ author: 'lena', body: 'use the\nscope' }] }] };
  const text = fixAllText({ pr, review: SEC, by: 'Codex' }, new Map([['clippy', 'unused variable']]));
  for (const s of ['conflicts with `main`', '`clippy` check failed', 'unused variable', 'lena asked for changes', '- `a.ts:2`: use the scope', "Codex's review of PR #812", '`src/peers.ts:88`']) expect(text).toContain(s);
});

test('a_dismissed_finding_goes_from_the_lines_the_marks_and_what_is_left_and_can_come_back', () => {
  const all = dismissed(undefined, 't1', SEC.bugs[0] as never);
  const { section, gone } = lessGone(SEC, goneOf(all, 't1'));
  expect(gone).toBe(1);
  expect(leftOf({ pr: PR, review: section })).toBe(1);
  expect(markOf(SEC, 'src/peers.ts')?.tone).toBe('bad');
  expect(markOf(section, 'src/peers.ts')).toBeUndefined();
  expect(markOf(section, 'src/util.ts')?.words.key).toBe('shell-task.review.unasked');
  expect(lessGone(SEC, goneOf(broughtBack(all, 't1'), 't1')).gone).toBe(0);
  expect(goneOf(all, 't2').size).toBe(0);
});

test('the_last_turn_that_ran_tests_speaks_for_the_task', () => {
  const turn = (idx: number, ...blocks: unknown[]) => ({ idx, body: { presentation: { blocks } } });
  const run = { type: 'tests', passed: 48, failed: 0, command: 'npm test' };
  expect(lastTests([turn(2, { type: 'markdown' }), turn(1, run), turn(0, { ...run, passed: 3 })])).toEqual({ passed: 48, failed: 0, command: 'npm test' });
  expect(lastTests([{ idx: 0 }, { idx: 1, body: { presentation: null } }])).toBeUndefined();
});
