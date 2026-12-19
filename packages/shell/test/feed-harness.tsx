// One turn's chat feed (frame/FeedView.tsx, ADR-0221) drawn from step events, as TaskTurn draws it: the tests that
// were the old transcript's (TurnTranscript, removed in phase 6) read the feed the user now sees.
import { createRoot, type Accessor, type JSX } from 'solid-js';
import type { EnvReveal } from '@wisp/ui';
import { FeedView } from '../src/frame/FeedView.tsx';
import { stepOpen, type StepOpen } from '../src/frame/step-open.ts';
import { useTurnFeed } from '../src/frame/turn-feed.ts';
import type { EventRow } from '../src/frame/task-rows.ts';
import type { TranscriptStepRow, WholeOutput } from '../src/frame/TurnTranscript.tsx';

/** A step event as the runtime stores it: `kind` and the rest of its body. */
export type Ev = { readonly seq: number; readonly kind: string; readonly t?: number } & Record<string, unknown>;

export const ev = (list: readonly Ev[]): EventRow[] =>
  list.map(({ seq, kind, t, ...body }) => ({ seq, turn_id: 'turn-1', t: t ?? seq * 10, kind, body: { kind, ...body } }) as EventRow);

export interface FeedOpts {
  readonly events: Accessor<readonly Ev[]>;
  readonly status?: Accessor<string>;
  readonly density?: Accessor<'quiet' | 'detailed'>;
  readonly open?: StepOpen;
  readonly env?: EnvReveal;
  readonly whole?: WholeOutput;
  readonly t?: (k: string, v?: Record<string, string | number>) => string;
}

/** A step row as the event that made it: a call (its output on it), a message or a thought; no seq: one after the last. */
export function evOf(rows: readonly TranscriptStepRow[]): Ev[] {
  let next = 1;
  return rows.map((r) => {
    const seq = r.seq ?? next;
    next = seq + 1;
    if (r.kind === 'text' || r.kind === 'thinking') return { seq, kind: r.kind, text: r.out ?? r.label ?? '' };
    return {
      seq,
      kind: 'tool',
      tool: r.kind,
      label: r.label ?? r.kind,
      callId: `c${seq}`,
      ...(r.title !== undefined && { title: r.title }),
      ...(r.detail !== undefined && { detail: r.detail }),
      ...(r.file !== undefined && { file: r.file }),
      ...(r.out !== undefined && { output: r.out }),
      ...(r.full !== undefined && { full: r.full }),
      ...(r.bad === true && { isError: true }),
    };
  });
}

/** The feed, made in the caller's owner (call it inside render). */
export function Feed(o: FeedOpts): JSX.Element {
  const open = o.open ?? createRoot(() => stepOpen());
  const status = o.status ?? (() => 'done');
  const density = o.density ?? (() => 'quiet' as const);
  const view = useTurnFeed({
    turnId: 'turn-1',
    taskId: 'task-1',
    peer: 'local' as never,
    events: () => ev(o.events()),
    status,
    endedAt: () => 100_000,
    density,
    thinking: () => false,
    open,
    onNotice: () => () => {},
  });
  return (
    <FeedView
      feed={view.feed}
      rows={view.rows}
      version={view.version}
      streaming={view.streaming}
      running={() => status() === 'running'}
      density={density}
      finals={() => []}
      figures={() => new Map()}
      env={o.env}
      open={open}
      whole={o.whole}
      here={(s) => s}
      chat
      t={(o.t ?? ((k: string) => k)) as never}
    />
  );
}
