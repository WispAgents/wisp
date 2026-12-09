// Try it two ways in Compare (v1 compare-metrics.js differsWords; F-comp-31, ADR-0056): the trial link on a row, its
// runs in order, and what differed in words. Kept apart from trial.ts, which New task loads on the first screen: only
// Compare (lazy) reads these. Pure, DOM-free.
import { SUBAGENT_NAME, type Variant } from './trial.ts';
import '../i18n/home.ts';

type T = (key: string, params?: Readonly<Record<string, string | number>>) => string;

export interface TrialDiff {
  readonly key: string;
  readonly values: readonly string[];
}

/** The link each run carries (runtime's `summary.trial`). */
export interface TrialLink {
  readonly group: string;
  readonly run: number;
  readonly runs?: readonly string[];
  /** none on the instant row, until the peer's arrives */
  readonly differs?: readonly TrialDiff[];
  readonly kept?: string | null;
}

/** summary.trial.differs in words: "Subagents: Opus → Haiku · Skills: on → off". `taskModel`: run A's model. */
export function differsWords(t: T, d: readonly TrialDiff[] | undefined, taskModel = ''): string {
  if (!d?.length) return t('shell.try.same');
  const value = (key: string, x: string): string => {
    if (key === 'subagentModel') return SUBAGENT_NAME[x] ?? (x || taskModel || t('shell.try.taskModel'));
    if (key === 'skills') return t(x === 'off' ? 'shell.try.offWord' : 'shell.try.onWord');
    return x;
  };
  const label = (key: string): string => (key === 'subagentModel' ? t('shell.try.subagents') : key === 'skills' ? t('shell.try.skills') : key);
  return d.map(({ key, values }) => `${label(key)}: ${values.map((x) => value(key, x)).join(' → ')}`).join(' · ');
}

/** The trial link on a row, if it carries one. */
export function trialOf(summary: Readonly<Record<string, unknown>> | undefined): TrialLink | undefined {
  const t = summary?.['trial'];
  return t && typeof t === 'object' && typeof (t as TrialLink).group === 'string' ? (t as TrialLink) : undefined;
}

/** A row's variant (runtime's `summary.variant`). */
export function variantOf(summary: Readonly<Record<string, unknown>> | undefined): Variant | undefined {
  const v = summary?.['variant'];
  return v && typeof v === 'object' ? (v as Variant) : undefined;
}

/** A trial's runs in run order (A, B), whatever order they were created in; other groups by age. */
export function runOrder<R extends { readonly created_at: number; readonly summary: Readonly<Record<string, unknown>> }>(rows: readonly R[]): R[] {
  return [...rows].sort((a, b) => (trialOf(a.summary)?.run ?? 0) - (trialOf(b.summary)?.run ?? 0) || a.created_at - b.created_at);
}
