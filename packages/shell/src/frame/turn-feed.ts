// One turn's chat feed (ADR-0221), made once per turn the first time it's drawn: its
// events go into @wisp/client's reducer as they come (only the new ones, once per change of the list), its end closes
// what's open, and its live text comes in on the task's `live` notices. The rows are the client's projection with the
// reader's prefs: Quiet or Detailed, Show thinking, and what they opened (frozen when the turn ends, so a turn never
// folds under the reader, and opening something in a folded one doesn't unfold it).
import { createEffect, createMemo, onCleanup, untrack, type Accessor } from 'solid-js';
import { createTurnFeed, isOpen, signal, type FeedPrefs, type FeedRow, type FeedStep, type LiveBlock, type LiveFrame, type PeerId, type TurnFeed, type TurnEnd } from '@wisp/client';
import { useSignal } from '@wisp/ui';
import type { StepOpen } from './step-open.ts';
import type { EventRow } from './task-rows.ts';

export interface TurnFeedView {
  readonly feed: TurnFeed;
  readonly rows: Accessor<readonly FeedRow[]>;
  readonly version: Accessor<number>;
  readonly streaming: Accessor<LiveBlock | undefined>;
  /** the running turn's `now` row: what it does now (its newest call) and its count */
  /** the working line: what runs now and how many calls so far; `doing`: the agent is writing its words or thinking
   *  (streamed live), which the line says in place of the last call it ran (QA #6) */
  readonly now: Accessor<{ readonly label?: string; readonly actions: number; readonly doing?: 'writing' | 'thinking' } | undefined>;
}

export interface TurnFeedOpts {
  readonly turnId: string;
  /** the task's bare id: the `live` notices it hears are this task's */
  readonly taskId: string;
  readonly peer: PeerId;
  readonly events: Accessor<readonly EventRow[]>;
  readonly status: Accessor<string>;
  readonly endedAt: Accessor<number | undefined>;
  readonly density: Accessor<'quiet' | 'detailed'>;
  readonly thinking: Accessor<boolean>;
  readonly open: StepOpen;
  readonly onNotice: (fn: (peer: PeerId, n: { readonly kind: string; readonly data?: unknown }) => void) => () => void;
}

const isRunning = (s: string): boolean => s === 'running' || s === 'starting';

/** An event of the task's topic as the reducer reads a step: its seq and time, and its body's fields. */
export function stepOf(e: EventRow): FeedStep {
  return { ...(e.body ?? {}), seq: e.seq, t: e.t ?? 0, kind: e.kind ?? e.body?.kind ?? '' };
}

/** The frames of a `live` notice for this task, or none. */
export function liveFrames(data: unknown, taskId: string): readonly LiveFrame[] {
  const d = data as { readonly session?: unknown; readonly frames?: unknown } | null | undefined;
  if (!d || d.session !== taskId || !Array.isArray(d.frames)) return [];
  return d.frames.filter((f): f is LiveFrame => typeof f === 'object' && f !== null && typeof (f as LiveFrame).key === 'string' && typeof (f as LiveFrame).offset === 'number');
}

export function useTurnFeed(o: TurnFeedOpts): TurnFeedView {
  const running = signal(isRunning(untrack(o.status)));
  const prefs = signal<FeedPrefs>({});
  const feed = createTurnFeed(o.turnId, running);
  // the events: the new ones since the last pass (a page loaded under them, or a list rebuilt: all again, the reducer
  // ignores a step it has)
  let fed = 0;
  let firstSeq: number | undefined;
  createEffect(() => {
    const list = o.events();
    const head = list[0]?.seq;
    const from = head === firstSeq && list.length >= fed ? fed : 0;
    firstSeq = head;
    fed = list.length;
    if (from < list.length) feed.push(list.slice(from).map(stepOf));
  });
  // its end: what's still open is done (it finished) or interrupted (stopped, failed)
  createEffect(() => {
    const st = o.status();
    running(isRunning(st));
    if (!isRunning(st) && st !== '') feed.end((st === 'done' ? 'finished' : 'cut') satisfies TurnEnd, o.endedAt() ?? Date.now());
  });
  // its live text: the task's `live` notices, this turn's frames
  const off = o.onNotice((peer, n) => {
    if (peer !== o.peer || n.kind !== 'live') return;
    const frames = liveFrames(n.data, o.taskId);
    if (frames.length > 0) feed.live(frames);
  });
  onCleanup(off);
  const version = useSignal(feed.version);
  // what the reader opened: by the item it opened, or the group's first item
  const opened = createMemo((): readonly number[] => {
    version();
    const out: number[] = [];
    for (const n of feed.ids()) {
      const it = feed.item(n);
      if (o.open.isOpen(`step:${it?.out?.seq ?? n}`) || o.open.isOpen(`group:${n}`) || o.open.isOpen(`edits:${n}`)) out.push(n);
    }
    return out;
  });
  let frozen: readonly number[] | undefined;
  createEffect(() => {
    const run = isRunning(o.status());
    let open: readonly number[];
    if (run) {
      frozen = undefined;
      open = opened();
    } else open = frozen ??= untrack(opened);
    prefs({ density: o.density(), thinking: o.thinking(), opened: open });
  });
  const rows = useSignal(feed.rows(prefs));
  const streaming = useSignal(feed.streaming);
  const now = createMemo(() => {
    const r = rows().at(-1);
    // words being written live, with no call under way: it writes (or thinks), whatever it ran before
    const live = streaming();
    const words = (open: boolean): { doing?: 'writing' | 'thinking' } => (live && !live.ended && !open ? { doing: live.thinking ? 'thinking' : 'writing' } : {});
    if (r?.kind === 'now') {
      const it = feed.item(r.items[0] ?? -1);
      const open = it !== undefined && (it.kind === 'tool' || it.kind === 'subagent') && isOpen(it.status);
      // a call that ended isn't what it does now (QA r2: the working line repeated the finished call above it)
      return { ...(open && it?.label !== undefined && { label: it.label }), actions: (r.counts ?? []).reduce((n, c) => n + c.n, 0), ...words(open) };
    }
    // Detailed draws no `now` row (every call is a row of its own): the working line still says what runs and how many
    version();
    if (!isRunning(o.status())) return undefined;
    let actions = 0;
    let label: string | undefined;
    let open = false;
    for (const n of feed.ids()) {
      const it = feed.item(n);
      if (it?.kind !== 'tool' && it?.kind !== 'subagent') continue;
      actions++;
      // the newest call still open, not the newest call (QA r2: calls run side by side)
      if (isOpen(it.status)) {
        open = true;
        if (it.label !== undefined) label = it.label;
      }
    }
    return { ...(label !== undefined && { label }), actions, ...words(open) };
  });
  return { feed, rows, version, streaming, now };
}
