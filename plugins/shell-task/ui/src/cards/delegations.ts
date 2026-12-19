// A hand-off's subagents: the step runtime writes when the lead delegates ("Delegated to a, b") and the records it
// keeps on the lead's turn (`turn.ext['wisp.runtime'].delegations`), joined with each child's live list row, so the
// step in the feed where the work went out shows how each subagent stands and opens it. DOM-free.
//
// A step finds its records by name and time: runtime stamps the records (`startedAt`) and then writes the step (its
// event's `t`) from one clock, one right after the other. Not by turn: the records a lead still owes move to its next
// turn when one starts (owed.rs `take_owed`), while the step stays where the hand-off happened.
import { subagentState, type SubagentOutcome } from '@wisp/shell/pure';
import '../i18n/lazy.ts';
import type { T, TurnDelegationDoc, TurnDoc } from './model.ts';

export interface DelegationSessionLike {
  readonly id: string;
  readonly state?: string;
  readonly agent?: string;
  readonly title?: string;
  readonly summary?: Readonly<Record<string, unknown>>;
}

export interface TurnDelegationRow {
  readonly id: string;
  readonly name: string;
  readonly agent: string;
  readonly line: string;
  /** what it does now (its newest step), while it works */
  readonly doing?: string;
  readonly outcome: SubagentOutcome;
  readonly status: string;
  readonly tone: 'accent' | 'warn' | 'bad' | 'good' | 'neutral';
  readonly live: boolean;
  readonly running: boolean;
  readonly openable: boolean;
  readonly place?: string;
  readonly startedAt?: number;
  readonly endedAt?: number;
}

/** A delegation record and the status of the turn that holds it now (its fallback when its child's row isn't here). */
export interface HandoffRecord {
  readonly rec: TurnDelegationDoc;
  readonly turnStatus: string;
  readonly turnId: string;
}

const bare = (k: string): string => k.slice(k.indexOf(':') + 1);
const str = (v: unknown): string => (typeof v === 'string' ? v : '');
const num = (v: unknown): number | undefined => (typeof v === 'number' && Number.isFinite(v) && v > 0 ? v : undefined);

/** runtime's hand-off step (more/delegate.rs `note_delegations`): "Delegated to a, b on Studio". */
const PREFIX = 'Delegated to ';
/** how far apart a record's `startedAt` and its step's `t` may be: written one after the other (ms) */
const BEFORE = 60_000;
const AFTER = 2_000;

/** Whom a hand-off step names, as it names them ("a", "b on Studio"); undefined when it isn't one. */
export function handoffNames(label: string): string[] | undefined {
  if (!label.startsWith(PREFIX)) return undefined;
  const names = label
    .slice(PREFIX.length)
    .split(', ')
    .map((n) => n.trim())
    .filter(Boolean);
  return names.length > 0 ? names : undefined;
}

/** How the step names a record: its name, and where it ran when that's another machine. */
const named = (r: TurnDelegationDoc): string => (r.place ? `${r.name} on ${r.place}` : r.name);

/**
 * The records a hand-off step stands for, in the order it names them: for each name, the record of that name written
 * closest to the step (none written within the window: none). `turns`: every turn of the lead; `turnId`: the step's.
 * A record without a time (none is written so; kept safe) counts only from the step's own turn.
 */
export function handoffRecords(step: { readonly label?: string | undefined; readonly t?: number | undefined }, turns: readonly TurnDoc[], turnId: string): HandoffRecord[] {
  const names = handoffNames(step.label ?? '');
  if (!names) return [];
  const all: HandoffRecord[] = [];
  for (const d of turns) for (const rec of d.ext?.['wisp.runtime']?.delegations ?? []) if (rec?.sessionId) all.push({ rec, turnStatus: d.status, turnId: d.id });
  const taken = new Set<string>();
  const out: HandoffRecord[] = [];
  for (const name of names) {
    let best: HandoffRecord | undefined;
    let gap = Number.POSITIVE_INFINITY;
    for (const x of all) {
      if (taken.has(x.rec.sessionId) || (x.rec.name !== name && named(x.rec) !== name)) continue;
      const at = num(x.rec.startedAt);
      if (step.t !== undefined && at !== undefined) {
        const d = step.t - at;
        if (d < -AFTER || d > BEFORE || Math.abs(d) >= gap) continue;
        best = x;
        gap = Math.abs(d);
      } else if (at === undefined && x.turnId === turnId && best === undefined) {
        best = x;
      }
    }
    if (best) {
      taken.add(best.rec.sessionId);
      out.push(best);
    }
  }
  return out;
}

const SAY: Readonly<Record<SubagentOutcome, string>> = {
  working: 'shell-task.delegations.working',
  asking: 'shell-task.delegations.asking',
  signedOut: 'shell-task.delegations.signedOut',
  limit: 'shell-task.delegations.limit',
  refused: 'shell-task.delegations.refused',
  failed: 'shell-task.delegations.failed',
  stopped: 'shell-task.delegations.stopped',
  blocked: 'shell-task.delegations.blocked',
  partial: 'shell-task.delegations.partial',
  done: 'shell-task.delegations.done',
};

/** One row per record (each child once), joined with its live list row when this wisp has it. */
export function delegationRows(items: readonly HandoffRecord[], sessions: readonly DelegationSessionLike[], harnessName: (id: string) => string, t: T): TurnDelegationRow[] {
  if (items.length === 0) return [];
  const byId = new Map<string, DelegationSessionLike>();
  for (const s of sessions) {
    byId.set(s.id, s);
    byId.set(bare(s.id), s);
  }
  const seen = new Set<string>();
  const out: TurnDelegationRow[] = [];
  for (const { rec, turnStatus } of items) {
    if (!rec?.sessionId || seen.has(rec.sessionId)) continue;
    seen.add(rec.sessionId);
    const far = rec.sessionId.includes('|');
    const row = far ? undefined : byId.get(rec.sessionId);
    const sum = row?.summary ?? {};
    const agent = row?.agent || rec.agent || '';
    const harness = harnessName(agent);
    const model = str(sum['model']) || rec.model || '';
    // its child's row when this wisp has it; one on another wisp stands as the lead's turn does
    const st = row ? subagentState(row.state ?? '', sum) : subagentState(turnStatus === 'running' ? 'running' : 'done', undefined);
    // its paths as its own folder names them: a doing-now line held the worktree's whole absolute path (QA #15)
    const cwd = str(sum['cwd']);
    const rel = (x: string): string => (cwd ? x.split(`${cwd}/`).join('') : x);
    const detail = rel(st.live ? str(sum['live']) : str(sum['preview']));
    const line = [model ? `${harness} · ${model}` : harness, detail].filter(Boolean).join(' — ');
    const startedAt = num(sum['startedAt']) ?? num(rec.startedAt);
    const endedAt = num(sum['endedAt']);
    out.push({
      id: rec.sessionId,
      name: rec.name || row?.title || harness,
      agent,
      line,
      ...(st.live && detail && { doing: detail }),
      outcome: st.outcome,
      status: t(SAY[st.outcome]),
      tone: st.tone,
      live: st.live,
      running: st.running,
      openable: !far,
      ...(rec.place && { place: rec.place }),
      ...(startedAt !== undefined && { startedAt }),
      ...(endedAt !== undefined && { endedAt }),
    });
  }
  return out;
}

/** A turn's own records as rows (each with that turn's status as its fallback). */
export function delegationsOf(d: TurnDoc, sessions: readonly DelegationSessionLike[], harnessName: (id: string) => string, t: T): TurnDelegationRow[] {
  const raw = d.ext?.['wisp.runtime']?.delegations;
  if (!Array.isArray(raw)) return [];
  return delegationRows(raw.map((rec) => ({ rec, turnStatus: d.status, turnId: d.id })), sessions, harnessName, t);
}

/** Elapsed or final duration in ms for a delegation row, or undefined when no start time is recorded. */
export function delegationTime(r: Pick<TurnDelegationRow, 'running' | 'startedAt' | 'endedAt'>, now: number): number | undefined {
  if (r.startedAt === undefined) return undefined;
  if (r.running) return Math.max(0, now - r.startedAt);
  return r.endedAt !== undefined && r.endedAt >= r.startedAt ? r.endedAt - r.startedAt : undefined;
}

/** The closed step's summary: how many stand each way, worst first (failed before done), each once. */
export interface HandoffTally {
  readonly outcome: SubagentOutcome;
  readonly tone: TurnDelegationRow['tone'];
  readonly n: number;
}
const ORDER: readonly SubagentOutcome[] = ['failed', 'refused', 'signedOut', 'limit', 'blocked', 'asking', 'working', 'partial', 'stopped', 'done'];
export function handoffTally(rows: readonly TurnDelegationRow[]): HandoffTally[] {
  return ORDER.map((outcome) => {
    const of = rows.filter((r) => r.outcome === outcome);
    return { outcome, tone: of[0]?.tone ?? 'neutral', n: of.length };
  }).filter((x) => x.n > 0);
}

/** Open on its own while one still works or one needs a look (failed, blocked, signed out…); folded once all are done. */
export function handoffOpens(rows: readonly TurnDelegationRow[]): boolean {
  return rows.some((r) => r.running || r.tone === 'bad' || r.tone === 'warn');
}

/** The hand-off's time: the longest of its subagents' (a running one's so far). */
export function handoffTime(rows: readonly TurnDelegationRow[], now: number): number | undefined {
  let most: number | undefined;
  for (const r of rows) {
    const ms = delegationTime(r, now);
    if (ms !== undefined && (most === undefined || ms > most)) most = ms;
  }
  return most;
}
