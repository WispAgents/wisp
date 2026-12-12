// Pick B (owner 2026-12-12, design/mockups/ship-dock-group.html): a phone's one line on the reply box holds the task's
// PRs and runs as chips: its own PR first, then the rest worst first, at most three whole, else two and `+N` (never +1).
import { expect, test } from 'vitest';
import { t } from '../src/i18n.ts';
import '../src/i18n/lazy.ts';
import { dockLine } from '../src/model/dock.ts';
import type { AttachedRun, PrSummary, ShipSession } from '../src/types.ts';

const pr = (number: number, over: Partial<PrSummary> = {}): PrSummary => ({ number, url: `https://github.com/o/r/pull/${number}`, title: '', state: 'OPEN', checks: { fail: 0, pending: 0, pass: 3 }, ...over }) as PrSummary;
const run = (id: number, workflow: string, status: string, conclusion: string, attachedAt: number): AttachedRun =>
  ({ repo: 'o/r', id, number: id, attempt: 1, workflow, title: '', event: 'push', branch: 'main', sha: '', url: '', status, conclusion, createdAt: '', startedAt: '', updatedAt: '', wake: true, woke: 0, checkedAt: 0, attachedAt, jobs: [] }) as AttachedRun;
const session = (over: Partial<ShipSession>): ShipSession => ({ id: 's1', project: 'o/r', ...over }) as ShipSession;

test('the screenshot: a merged PR and a running release read as two chips, the PR first', () => {
  const line = dockLine(t, session({ pr: pr(1510, { state: 'MERGED' }), runs: [run(232, 'release', 'in_progress', '', 1)] }));
  expect(line.shown.map((c) => [c.label, c.icon, c.tone])).toEqual([['#1510', 'merge', 'accent'], ['release', 'play', 'warn']]);
  expect(line.more).toBe(0);
  expect(line.label).toBe('PR #1510, 1 run');
});

test('past three, the failed run shows beside the PR and the rest is +N', () => {
  const runs = [run(1, 'Docs', 'completed', 'success', 4), run(2, 'Release', 'in_progress', '', 3), run(3, 'Deploy site', 'completed', 'failure', 2)];
  const line = dockLine(t, session({ pr: pr(812), runs }));
  expect(line.shown.map((c) => c.label)).toEqual(['#812', 'Deploy site']);
  expect(line.more).toBe(2);
  expect(line.label).toBe('PR #812, 3 runs');
});

test('three fit whole: no +1', () => {
  const line = dockLine(t, session({ pr: pr(812), runs: [run(1, 'Docs', 'completed', 'success', 2), run(2, 'Deploy', 'completed', 'failure', 1)] }));
  expect(line.shown.map((c) => c.label)).toEqual(['#812', 'Deploy', 'Docs']);
  expect(line.more).toBe(0);
});

test('runs alone go worst first; another repo PR says its repo', () => {
  expect(dockLine(t, session({ runs: [run(1, 'Docs', 'completed', 'success', 2), run(2, 'Deploy', 'completed', 'failure', 1)] })).shown.map((c) => c.label)).toEqual(['Deploy', 'Docs']);
  const two = dockLine(t, session({ pr: pr(5), prs: [{ repo: 'o/lib', pr: pr(9) }] }));
  expect(two.shown.map((c) => c.label)).toEqual(['#5', 'o/lib #9']);
  expect(two.label).toBe('2 PRs');
});
