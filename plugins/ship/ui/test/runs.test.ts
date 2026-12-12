// ADR-0176: a task's GitHub Actions runs as the Runs card, the row's chip and a run link's chip read them.
import { expect, test } from 'vitest';
import { t } from '../src/i18n.ts';
import '../src/i18n/lazy.ts';
import { jobName, jobsInOrder, jobState, jobTime, runKeyOf, runLabel, runLine, runOfLink, runState, runSub, runTone, span, worstRun } from '../src/model/runs.ts';
import type { AttachedRun, RunJob, ShipSession } from '../src/types.ts';

const NOW = Date.parse('2026-12-05T10:04:12Z');
const job = (name: string, status: string, conclusion = '', startedAt = '', completedAt = ''): RunJob => ({ id: name.length, name, status, conclusion, startedAt, completedAt, url: '' });
const run = (over: Partial<AttachedRun> = {}): AttachedRun => ({
  repo: 'WispAgents/wisp', id: 4_821_000, number: 4821, attempt: 1, workflow: 'Release', title: 'chore: release 2.4.0', event: 'push',
  branch: 'main', sha: 'a1b2c3d4e5f6', url: 'https://github.com/WispAgents/wisp/actions/runs/4821000', status: 'in_progress', conclusion: '',
  createdAt: '2026-12-05T09:59:58Z', startedAt: '2026-12-05T10:00:00Z', updatedAt: '2026-12-05T10:06:40Z',
  jobs: [
    job('build', 'completed', 'success', '2026-12-05T10:00:00Z', '2026-12-05T10:01:02Z'),
    job('publish-npm', 'in_progress', '', '2026-12-05T10:03:41Z'),
    job('tap', 'queued'),
  ],
  wake: true, woke: 0, checkedAt: NOW, attachedAt: NOW - 1_000, ...over,
});

test('a running run says how long and how many jobs are done', () => {
  const r = run();
  expect(runTone(r)).toBe('pending');
  expect(runLabel(r)).toBe('Release · run #4821');
  expect(runLabel(run({ workflow: '' }))).toBe('Run #4821');
  expect(runSub(t, r, NOW)).toBe('running 4m 12s · main · a1b2c3d');
  expect(runLine(t, r, NOW)).toBe('running 4m 12s · 1 of 3 jobs done');
  expect(runState(t, run({ status: 'queued' }), NOW)).toBe('queued');
});

test('an ended run says how it ended and how long it took', () => {
  expect(runState(t, run({ status: 'completed', conclusion: 'failure' }), NOW)).toBe('failed after 6m 40s');
  expect(runState(t, run({ status: 'completed', conclusion: 'success' }), NOW)).toBe('passed in 6m 40s');
  expect(runState(t, run({ status: 'completed', conclusion: 'cancelled' }), NOW)).toBe('cancelled after 6m 40s');
  expect(runTone(run({ status: 'completed', conclusion: 'timed_out' }))).toBe('fail');
  expect(runTone(run({ status: 'completed', conclusion: 'skipped' }))).toBe('neutral');
});

test('jobs list failed and running first, each with its time or what it waits for', () => {
  const r = run({ jobs: [...run().jobs, job('test (22)', 'completed', 'failure', '2026-12-05T10:00:00Z', '2026-12-05T10:02:40Z')] });
  expect(jobsInOrder(r).map((j) => j.name)).toEqual(['test (22)', 'publish-npm', 'tap', 'build']);
  expect(r.jobs.map(jobState)).toEqual(['pass', 'pending', 'pending', 'fail']);
  expect(r.jobs.map((j) => jobTime(t, j, NOW))).toEqual(['1m 02s', '31s', 'waiting', '2m 40s']);
  expect(jobTime(t, job('docs', 'completed', 'skipped'), NOW)).toBe('skipped');
  expect([span(45_000), span(3_720_000)]).toEqual(['45s', '1h 2m']);
});

test("the row's chip shows the failed run over the running one, and none once all passed", () => {
  const failed = run({ id: 2, status: 'completed', conclusion: 'failure' });
  expect(worstRun([run(), failed])?.id).toBe(2);
  expect(worstRun([run({ status: 'completed', conclusion: 'success' })])).toBeUndefined();
});

test("a run's link, any page of it, is the task's run; another repo's or a PR isn't", () => {
  const s: ShipSession = { id: 'p:t1', agent: 'claude', runs: [run()] };
  expect(runKeyOf('https://github.com/WispAgents/Wisp/actions/runs/4821000/job/9')).toBe('wispagents/wisp#4821000');
  expect(runOfLink(s, 'https://github.com/wispagents/wisp/actions/runs/4821000/attempts/2')?.number).toBe(4821);
  expect(runOfLink(s, 'https://github.com/other/wisp/actions/runs/4821000')).toBeUndefined();
  expect(runOfLink(s, 'https://github.com/WispAgents/wisp/pull/4821000')).toBeUndefined();
  expect(runOfLink(s, 'https://github.com/WispAgents/wisp/actions/workflows/release.yml')).toBeUndefined();
});

test('a skipped job says skipped, not 0s, and the calling job\'s prefix drops when all share it', () => {
  expect(jobTime(t, job('full', 'completed', 'skipped', '2026-12-05T10:00:00Z', '2026-12-05T10:00:00Z'), NOW)).toBe('skipped');
  const r = run({ jobs: [job('affected set (report only)', 'completed', 'success'), job('quick / lint', 'queued'), job('quick / node (ubuntu-latest, node 22)', 'queued'), job('full', 'completed', 'skipped')] });
  expect(r.jobs.map((j) => jobName(r, j.name))).toEqual(['affected set (report only)', 'lint', 'node (ubuntu-latest, node 22)', 'full']);
  const two = run({ jobs: [job('quick / lint', 'queued'), job('full / lint', 'queued')] });
  expect(two.jobs.map((j) => jobName(two, j.name))).toEqual(['quick / lint', 'full / lint']);
});
