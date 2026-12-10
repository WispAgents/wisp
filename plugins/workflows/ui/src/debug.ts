// The board's Debug panel (ADR-0204, mock B in design/mockups/workflow-debug.html): the reads it sends and how their
// answers become what it draws. The reads are the same catalogue commands as `wisp workflows why|inspect|timeline` and
// the agent's `workflows_why` …, so the panel, the CLI and an agent say the same thing. Pure but for the commands.
import { defineCommand, type EntityKey } from '@wisp/client';
import type { TimeBar } from '@wisp/ui';

/** A read of what one path in an expression gave (plugins/workflows/core/src/trace.rs `read_of`). */
export interface ReadPath {
  readonly path?: string;
  readonly step?: string;
  readonly value?: unknown;
  /** why it read nothing: `tasks.find.output has no failures (it has text)` */
  readonly empty?: string | null;
}
export interface Read {
  /** foreach, if, prompt, … */
  readonly field?: string;
  readonly expr?: string;
  readonly value?: unknown;
  readonly paths?: readonly ReadPath[];
}

/** `workflows.why`'s answer (core/src/debug.rs `why`). */
export interface WhyStep {
  readonly node: string;
  readonly step: string;
  readonly state: string;
  /** `fix: skipped: foreach … gave no items` */
  readonly summary: string;
  readonly reasons?: readonly string[];
  readonly reads?: readonly Read[];
  readonly task?: string | null;
  /** the steps after it, with their state: `report (done)` */
  readonly before?: readonly string[];
}
export interface Why {
  readonly summary?: readonly string[];
  readonly warnings?: readonly string[];
  readonly roots?: readonly string[];
  readonly steps?: readonly WhyStep[];
}

/** `workflows.inspect`'s answer, one step (core/src/debug.rs `inspect`). */
export interface Try {
  readonly startedAt?: number;
  readonly prompt?: string;
  readonly reads?: readonly Read[];
  readonly event?: string;
  readonly at?: number;
  readonly why?: string;
  readonly ended?: {
    readonly at?: number;
    readonly why?: string;
    readonly ok?: boolean | null;
    readonly cost?: number | null;
  };
}
export interface Inspected {
  readonly node: string;
  readonly step: string;
  readonly state: string;
  readonly why?: string;
  readonly task?: string | null;
  readonly attempts?: number;
  readonly cost?: number;
  readonly output?: unknown;
  readonly tries?: readonly Try[];
  readonly readBy?: readonly {
    readonly node?: string;
    readonly field?: string;
    readonly path?: string;
    readonly got?: unknown;
    readonly empty?: string | null;
  }[];
  readonly held?: readonly { readonly at?: number; readonly why?: string }[];
  readonly note?: string;
}

/** `workflows.timeline`'s answer (core/src/debug.rs `timeline`). */
export interface Timed {
  readonly id: string;
  readonly step: string;
  readonly state: string;
  readonly readyAt: number;
  readonly startedAt?: number | null;
  readonly endedAt?: number | null;
  readonly waitMs?: number | null;
  readonly workMs?: number | null;
  readonly cost?: number;
  readonly critical?: boolean;
}
export interface Timeline {
  readonly startedAt: number;
  readonly endedAt?: number | null;
  readonly totalMs: number;
  readonly steps: readonly Timed[];
  readonly criticalPath?: readonly string[];
  readonly slowest?: string | null;
  readonly waitedLongest?: string | null;
  readonly waitMs?: number;
}

type ReadArgs = { session: EntityKey; run: string; step?: string };
const wire = (a: ReadArgs): Record<string, string> => ({ id: a.run, ...(a.step ? { step: a.step } : {}) });

// each written out (not made by a helper): tools/check and the web mock read the ids where defineCommand names them
export const whyRead = defineCommand<ReadArgs, Why>({ id: 'workflows.why', owner: (a) => a.session, wire, optimistic: 'none', pending: 'the run’s trace' });
export const inspectRead = defineCommand<ReadArgs, { readonly steps: readonly Inspected[] }>({
  id: 'workflows.inspect',
  owner: (a) => a.session,
  wire,
  optimistic: 'none',
  pending: 'the run’s trace',
});
export const timelineRead = defineCommand<ReadArgs, Timeline>({
  id: 'workflows.timeline',
  owner: (a) => a.session,
  wire,
  optimistic: 'none',
  pending: 'the run’s trace',
});

/** `workflows.rerun`: a new run from this step on, the steps before it kept (their outputs); its task opens. */
export const rerunFrom = defineCommand<{ session: EntityKey; run: string; from: string }, { id: string; said?: string }>({
  id: 'workflows.rerun',
  owner: (a) => a.session,
  wire: (a) => ({ id: a.run, from: a.from }),
  optimistic: 'none',
  pending: 'the rerun',
});

/** "Ask an agent" (Debug this run): a task in the run's folder, with the run's agent, told where to look. */
export const askAgent = defineCommand<
  {
    session: EntityKey;
    prompt: string;
    title: string;
    cwd?: string;
    agent?: string;
  },
  { id: string }
>({
  id: 'runtime.create',
  owner: (a) => a.session,
  wire: (a) => ({
    prompt: a.prompt,
    title: a.title,
    ...(a.cwd ? { cwd: a.cwd } : {}),
    ...(a.agent ? { agent: a.agent } : {}),
  }),
  optimistic: 'none',
  pending: 'the debugging task',
});

/** The prompt the debugging task starts with: which run, the tools that read it, what to hand back. */
export const debugPrompt = (run: string, workflow: string, step?: string): string =>
  [
    `Debug the "${workflow}" workflow run ${run}${step ? `, starting with its step ${step}` : ''}.`,
    `Read it with wisp's tools: workflows_why ${run} first, then workflows_inspect and workflows_timeline where they help (the CLI: wisp workflows why ${run}).`,
    'Tell me in plain words what went wrong and why, then propose the smallest change to the workflow (or to what it runs) that fixes it, as a diff.',
    "Don't apply it or rerun anything until I say so.",
  ].join('\n');

/** A value as one short line: `nothing` for null, empty lists and texts. */
export const short = (v: unknown, max = 80): string => {
  if (v === null || v === undefined || v === '' || (Array.isArray(v) && v.length === 0)) return 'nothing';
  const s = typeof v === 'string' ? v : JSON.stringify(v);
  return s.length > max ? `${s.slice(0, max - 1)}…` : s;
};

/** One line per read: `foreach ${{ tasks.find.output.failures }} → nothing (tasks.find.output has no failures (it has text))`. */
export const readLine = (r: Read): string => {
  const empty = r.paths?.find((p) => p.empty)?.empty;
  return `${r.field ?? 'read'} ${r.expr ?? ''} → ${short(r.value)}${empty ? ` (${empty})` : ''}`.replace(/\s+/g, ' ').trim();
};

/** A duration in ms as `14s`, `1m 32s`, `519.9s` under 10 min with a tenth when it's short. */
export const secs = (ms: number | null | undefined): string => {
  if (ms === null || ms === undefined) return '—';
  const s = ms / 1000;
  if (s < 60) return `${s < 10 ? s.toFixed(1) : Math.round(s)}s`;
  const m = Math.floor(s / 60);
  return `${m}m ${Math.round(s - m * 60)}s`;
};

/** A cost as `$0.12`; under a cent `<$0.01` (not `$0.00`: it did cost something). */
export const cents = (usd: number): string => (usd > 0 && usd < 0.005 ? '<$0.01' : `$${usd.toFixed(2)}`);

/** The timeline as TimeBars: every step on the run's axis, its wait then its work. */
export function bars(tl: Timeline, now: number): TimeBar[] {
  const end = tl.endedAt ?? Math.max(now, tl.startedAt + tl.totalMs);
  const span = Math.max(1, end - tl.startedAt);
  const of = (ms: number): number => ms / span;
  return tl.steps.map((s) => {
    const ran = typeof s.startedAt === 'number';
    const wait = ran ? (s.waitMs ?? 0) : 0;
    const work = ran ? (s.workMs ?? 0) : 0;
    const ready = Math.max(0, s.readyAt - tl.startedAt);
    const tip = ran ? `${s.id}: waited ${secs(wait)} · worked ${secs(work)}${s.cost ? ` · ${cents(s.cost)}` : ''}` : `${s.id}: ${s.state}, never ran`;
    return {
      key: s.id,
      label: s.id,
      at: of(ready),
      wait: of(wait),
      work: of(work),
      ...(s.critical ? { critical: true } : {}),
      ...(ran ? {} : { never: true }),
      value: ran ? secs(wait + work) : '—',
      tip,
    };
  });
}

/** The line under the timeline: what made the run long. */
export function slowLine(tl: Timeline): string | undefined {
  const waited = tl.steps.find((s) => s.id === tl.waitedLongest);
  const slow = tl.steps.find((s) => s.id === tl.slowest);
  const total = Math.max(1, tl.totalMs);
  if (waited && (waited.waitMs ?? 0) > (slow?.workMs ?? 0)) {
    const share = Math.round(((tl.waitMs ?? waited.waitMs ?? 0) / total) * 100);
    return `${waited.id} waited ${secs(waited.waitMs)} before it started and worked ${secs(waited.workMs)}; ${share}% of the run was waiting`;
  }
  if (slow) return `${slow.id} took longest: ${secs(slow.workMs)} of ${secs(total)}`;
  return undefined;
}

/** The tone a step's state shows in. */
export const toneOf = (state: string): 'good' | 'bad' | 'warn' | 'neutral' =>
  state === 'done' ? 'good' : state === 'failed' ? 'bad' : state === 'skipped' || state === 'waiting' ? 'neutral' : 'warn';
