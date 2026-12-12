// A task's GitHub Actions runs as the Runs card, the row's chip and a run link's chip read them (ADR-0176). Pure: the
// words come through `t`, the clock through `now`, so the tests give both.
import type { Key, T } from '../i18n.ts';
import '../i18n/lazy.ts';
import type { AttachedRun, RunJob } from '../types.ts';
import { FAILED, isDone, runTone, type RunTone } from './run-match.ts';

export { isDone, runKeyOf, runOfLink, runsOf, runTone, worstRun, type RunTone } from './run-match.ts';

export type JobState = 'pass' | 'fail' | 'pending' | 'skipped';

/** `Release · run #4821` (GitHub's run number; its id when GitHub gave none). The word `run` stays: a workflow named
 *  `pr` read `pr #2870`, a PR number beside the PR card's own. */
export const runLabel = (r: Pick<AttachedRun, 'workflow' | 'number' | 'id'>): string =>
  r.workflow ? `${r.workflow} · run #${r.number || r.id}` : `Run #${r.number || r.id}`;

/** A job's name without the calling job's `quick / ` when every called job shares it: the card is narrow, and the
 *  prefix pushed what differs (`node (ubuntu-latest, node 22)`) out of sight. */
export function jobName(r: Pick<AttachedRun, 'jobs'>, name: string): string {
  const heads = new Set(r.jobs.map((j) => j.name.split(' / ', 1)[0]).filter((_, i) => r.jobs[i]!.name.includes(' / ')));
  const [head] = heads;
  return heads.size === 1 && head !== undefined && name.startsWith(`${head} / `) ? name.slice(head.length + 3) : name;
}

export function jobState(j: Pick<RunJob, 'status' | 'conclusion'>): JobState {
  if (j.status !== 'completed') return 'pending';
  if (j.conclusion === 'success') return 'pass';
  if (FAILED.has(j.conclusion)) return 'fail';
  return 'skipped';
}

const ms = (iso: string): number | undefined => {
  const n = iso ? Date.parse(iso) : NaN;
  return Number.isFinite(n) ? n : undefined;
};

/** `45s`, `4m 12s`, `1h 2m`. */
export function span(d: number): string {
  const s = Math.max(0, Math.round(d / 1000));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, '0')}s`;
  return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
}

/** How long it ran (to now while it runs). */
export function runElapsed(r: AttachedRun, now: number): string | undefined {
  const from = ms(r.startedAt) ?? ms(r.createdAt);
  if (from === undefined) return undefined;
  const to = isDone(r) ? (ms(r.updatedAt) ?? now) : now;
  return span(to - from);
}

/** A job's time, or what it waits for. */
export function jobTime(t: T, j: RunJob, now: number): string {
  const from = ms(j.startedAt);
  if (j.status === 'completed') {
    // a skipped job ends the moment it starts: `0s` read as a job that ran
    if (jobState(j) === 'skipped') return t('wisp.ship.runs.skipped');
    const to = ms(j.completedAt);
    return from !== undefined && to !== undefined ? span(to - from) : '';
  }
  return from !== undefined ? span(now - from) : t('wisp.ship.runs.waiting');
}

/** The run's state in words: `running 4m 12s`, `queued`, `passed in 1m 50s`, `failed after 6m 40s`. */
export function runState(t: T, r: AttachedRun, now: number): string {
  const took = runElapsed(r, now) ?? '';
  if (!isDone(r)) return r.status === 'in_progress' ? t('wisp.ship.runs.running', { took }) : t('wisp.ship.runs.queued');
  const key: Key = ({ pass: 'wisp.ship.runs.passed', fail: 'wisp.ship.runs.failed', pending: 'wisp.ship.runs.queued', neutral: 'wisp.ship.runs.ended' } as const)[runTone(r)];
  return t(key, { took, conclusion: r.conclusion.replace(/_/g, ' ') });
}

/** The card's sub line: `running 4m 12s · main · a1b2c3d`. The state leads: a long branch cut it off the narrow card. */
export function runSub(t: T, r: AttachedRun, now: number): string {
  return [runState(t, r, now), r.branch, r.sha.slice(0, 7)].filter(Boolean).join(' · ');
}

/** The row chip's tooltip and a run link's hover line. */
export function runLine(t: T, r: AttachedRun, now: number): string {
  const jobs = r.jobs.length;
  const done = r.jobs.filter((j) => j.status === 'completed').length;
  const state = runState(t, r, now);
  return !isDone(r) && jobs > 0 ? `${state} · ${t('wisp.ship.runs.jobsDone', { done, jobs })}` : state;
}

/** Jobs as the card lists them: failed and running first, in GitHub's order otherwise. */
export function jobsInOrder(r: AttachedRun): readonly RunJob[] {
  const rank = (j: RunJob): number => ({ fail: 0, pending: 1, pass: 2, skipped: 3 })[jobState(j)];
  return [...r.jobs].map((j, i) => ({ j, i })).sort((a, b) => rank(a.j) - rank(b.j) || a.i - b.i).map((x) => x.j);
}

/** `owner/repo#id`: how the commands name a run. */
export const runRef = (r: Pick<AttachedRun, 'repo' | 'id'>): string => `${r.repo}#${r.id}`;
