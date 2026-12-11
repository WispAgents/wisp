// How a subagent's task stands, from its list row (runtime's `state` and `summary`): working, asking, or how its last
// run ended. One rule for every place that lists a task's subagents (the hand-off step in the feed, the Team tab), so
// a run that failed, hit a limit or found its harness signed out never reads Done (its `status` is "blocked" then, and
// `halt` says why: summary.rs). Pure.

export type SubagentOutcome = 'working' | 'asking' | 'signedOut' | 'limit' | 'refused' | 'failed' | 'stopped' | 'blocked' | 'partial' | 'done';

export interface SubagentState {
  readonly outcome: SubagentOutcome;
  readonly tone: 'accent' | 'warn' | 'bad' | 'good' | 'neutral';
  /** still at it (working or asking) */
  readonly running: boolean;
  /** at work now: its line is its live step */
  readonly live: boolean;
}

const str = (v: unknown): string => (typeof v === 'string' ? v : '');

/** `state`: the task's (running, waiting, review, done…); `summary`: its list row's summary. */
export function subagentState(state: string, summary: Readonly<Record<string, unknown>> | undefined): SubagentState {
  const s = summary ?? {};
  const status = str(s['status']);
  const halt = str(s['halt']);
  const end = (outcome: SubagentOutcome, tone: SubagentState['tone']): SubagentState => ({ outcome, tone, running: false, live: false });
  if (state === 'running') return { outcome: 'working', tone: 'accent', running: true, live: true };
  if (state === 'waiting') return { outcome: 'asking', tone: 'warn', running: true, live: false };
  if (s['stopped'] === true || status === 'stopped') return end('stopped', 'neutral');
  if (halt === 'signedOut') return end('signedOut', 'warn');
  if (halt === 'limit') return end('limit', 'warn');
  if (halt === 'refused') return end('refused', 'bad');
  if (halt === 'failed' || status === 'error' || status === 'failed' || state === 'error') return end('failed', 'bad');
  if (status === 'blocked') return end('blocked', 'warn');
  if (status === 'partial') return end('partial', 'warn');
  return end('done', 'good');
}
