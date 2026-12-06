// The light half of a task's runs (ADR-0174): what the extensions' `if` matchers in index.ts read on every row and
// every link, so it loads with the first screen. No words here: those are model/runs.ts's, with the lazy strings.
import type { AttachedRun, ShipSession } from '../types.ts';

export type RunTone = 'pending' | 'pass' | 'fail' | 'neutral';

export const FAILED = new Set(['failure', 'timed_out', 'action_required', 'startup_failure']);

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
