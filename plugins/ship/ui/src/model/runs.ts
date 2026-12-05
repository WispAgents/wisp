// A task's GitHub Actions runs as the Runs card, the row's chip and a run link's chip read them (ADR-0174). Pure: the
// words come through `t`, the clock through `now`, so the tests give both.
import type { Key, T } from '../i18n.ts';
import '../i18n/lazy.ts';
import type { AttachedRun, RunJob, ShipSession } from '../types.ts';

export type RunTone = 'pending' | 'pass' | 'fail' | 'neutral';
export type JobState = 'pass' | 'fail' | 'pending' | 'skipped';

const FAILED = new Set(['failure', 'timed_out', 'action_required', 'startup_failure']);

export const runsOf = (s: ShipSession | undefined): readonly AttachedRun[] => s?.runs ?? [];
export const isDone = (r: Pick<AttachedRun, 'status'>): boolean => r.status === 'completed';

/** The run's colour: running or queued, passed, failed, or neither (cancelled, skipped). */
export function runTone(r: Pick<AttachedRun, 'status' | 'conclusion'>): RunTone {
  if (!isDone(r)) return 'pending';
  if (r.conclusion === 'success') return 'pass';
  return FAILED.has(r.conclusion) ? 'fail' : 'neutral';
}

/** The worst of a task's runs, for the row's chip: failed over running over the rest. */
export function worstRun(runs: readonly AttachedRun[]): AttachedRun | undefined {
  return runs.find((r) => runTone(r) === 'fail') ?? runs.find((r) => runTone(r) === 'pending');
}

/** `Release #4821` (GitHub's run number; its id when GitHub gave none). */
export const runLabel = (r: Pick<AttachedRun, 'workflow' | 'number' | 'id'>): string => `${r.workflow || 'Run'} #${r.number || r.id}`;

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
    const to = ms(j.completedAt);
    return from !== undefined && to !== undefined ? span(to - from) : jobState(j) === 'skipped' ? t('wisp.ship.runs.skipped') : '';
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

/** The card's sub line: `main · a1b2c3d · running 4m 12s`. */
export function runSub(t: T, r: AttachedRun, now: number): string {
  return [r.branch, r.sha.slice(0, 7), runState(t, r, now)].filter(Boolean).join(' · ');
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

const RUN_URL = /^https?:\/\/(?:www\.)?github\.com\/([\w.-]+)\/([\w.-]+)\/actions\/runs\/([1-9]\d{0,19})(?:[/?#].*)?$/i;

/** `owner/repo#id` of a GitHub Actions run link, lower-cased, or undefined. */
export function runKeyOf(href: string): string | undefined {
  const m = RUN_URL.exec(href.trim());
  return m ? `${(m[1] ?? '').toLowerCase()}/${(m[2] ?? '').toLowerCase()}#${m[3] ?? ''}` : undefined;
}

/** The task's run a link names (any of its pages: a job, an attempt), or undefined. */
export function runOfLink(s: ShipSession | undefined, href: string | undefined): AttachedRun | undefined {
  const k = href ? runKeyOf(href) : undefined;
  if (!k) return undefined;
  return runsOf(s).find((r) => `${r.repo.toLowerCase()}#${r.id}` === k);
}

/** `owner/repo#id`: how the commands name a run. */
export const runRef = (r: Pick<AttachedRun, 'repo' | 'id'>): string => `${r.repo}#${r.id}`;
