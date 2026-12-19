// Find in a task (R4-3): what the words match, as data. It reads the step rows the transcripts are drawn from (the
// same rows, so a hit names the step its transcript draws), never the page: a step's detail and a folded cluster's
// steps aren't in the page until opened. A step's output is read as the step shows it (stepOutput): a .env file's
// masked text, its value only once Reveal brought it. The turns the window sends as stubs have no rows here: the
// server searches those (`runtime.searchTask`) and its hits stand in for theirs until the turn is opened.
import { withoutBlocks } from '@wisp/client';
import type { EnvReveal } from '@wisp/ui';
import { stepIdOf } from './step-open.ts';
import { stepOutput, type TranscriptStepRow } from './TurnTranscript.tsx';

/** How a turn's .env outputs show: masked unless that step was revealed (env-reveal.ts). */
export interface FindEnv {
  on(): boolean;
  shown(id: string): boolean;
  raw(id: string): string | undefined;
  /** a clipped step's whole output once Show all fetched it (step-open.ts), by the event that carried it */
  whole?(seq: number): string | undefined;
}

/** A turn's Reveal (env-reveal.ts) as Find and Copy read it: the revealed output's text, and the whole output its
 *  Show all fetched (`whole`), when it did. */
export function findEnvOf(env: EnvReveal, whole?: (seq: number) => string | undefined): FindEnv {
  return {
    ...(whole && { whole }),
    on: env.on,
    shown: env.shown,
    raw: (id) => {
      const r = env.raw?.(id);
      const v = r?.['output'] ?? r?.['text'];
      return typeof v === 'string' ? v : undefined;
    },
  };
}

export interface FindTurn {
  readonly turnId: string;
  /** the window sent it as a stub: no rows, the server's hits count for it */
  readonly stub: boolean;
  readonly steps: readonly TranscriptStepRow[];
  readonly env?: FindEnv;
}

export interface FindHit {
  readonly turnId: string;
  /** the step's id in its turn (step-open.ts); a server hit has its event's seq only */
  readonly stepId?: string;
  readonly seq?: number;
  /** a loaded tool row's own event when `seq` is its output's or it has none (TranscriptStepRow.at) */
  readonly at?: number;
  readonly snippet?: string;
  /** which of the step's occurrences of the words this hit is (0 first): one hit per occurrence (QA #11) */
  readonly nth?: number;
}

/** What a step says that Find reads, as its transcript shows it. */
export function stepTexts(a: TranscriptStepRow, id: string, env?: FindEnv): string[] {
  // an answer's ```wisp block is drawn as blocks, never as its JSON: Find doesn't hit what isn't on the page
  if (a.kind === 'text') return [withoutBlocks(a.label ?? '')];
  if (a.kind === 'thinking') return [a.out ?? a.label ?? ''];
  return [a.label ?? '', a.title ?? '', a.detail ?? '', shownOutput(a, id, env) ?? ''];
}

/** A step's output as its opened detail shows it: masked unless revealed (stepOutput), or the whole of a clipped one
 *  once its Show all fetched it (a masked step offers no Show all). */
export function shownOutput(a: TranscriptStepRow, id: string, env?: FindEnv): string | undefined {
  const out = stepOutput(a, env?.on() ?? true, env?.shown(id) ?? false, env?.raw(id));
  const whole = out && !out.env && a.seq !== undefined ? env?.whole?.(a.seq) : undefined;
  return whole ?? out?.text;
}

/** How often `q` (lower case) occurs in `s`, not overlapping, as find-mark.ts marks it. */
function occurrences(s: string, q: string): number {
  const t = s.toLowerCase();
  let n = 0;
  for (let at = t.indexOf(q); at >= 0; at = t.indexOf(q, at + q.length)) n++;
  return n;
}

/** Where each occurrence of `query` (case-insensitive) is in the loaded turns, in order: one hit per occurrence, so the
 *  counter counts what the page marks (QA #11). The answer under the feed is a hit too, by its anchor `answer`. */
export function findInTurns(turns: readonly FindTurn[], query: string): FindHit[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const out: FindHit[] = [];
  for (const t of turns) {
    if (t.stub) continue;
    t.steps.forEach((a, i) => {
      const id = a.answer ? 'answer' : stepIdOf(a, i);
      // a text said twice (a label that is its title) is counted once
      const n = [...new Set(stepTexts(a, id, t.env))].reduce((m, s) => m + occurrences(s, q), 0);
      for (let k = 0; k < n; k++) out.push({ turnId: t.turnId, stepId: id, nth: k, ...(a.seq !== undefined && { seq: a.seq }), ...(a.at !== undefined && { at: a.at }) });
    });
  }
  return out;
}

/** Every hit in the task's order: the loaded turns' own, and the server's for the turns still stubs. */
export function mergeHits(turns: readonly FindTurn[], local: readonly FindHit[], remote: readonly FindHit[]): FindHit[] {
  const stubs = new Set(turns.filter((t) => t.stub).map((t) => t.turnId));
  const of = new Map<string, FindHit[]>();
  for (const h of [...local, ...remote.filter((r) => stubs.has(r.turnId))]) of.set(h.turnId, [...(of.get(h.turnId) ?? []), h]);
  return turns.flatMap((t) => of.get(t.turnId) ?? []);
}

/** Where to go once a stubbed turn's hit landed whole: its step by the same event, else the turn's first hit. The
 *  server keys a tool with a separate output by the output's event, as the row does (step_find.rs); a tool's own event
 *  (`at`) is matched too, so a tool row with no output (its id `index:<n>`) is still found. */
export function landed(hits: readonly FindHit[], was: FindHit): number {
  const i = was.seq === undefined ? -1 : hits.findIndex((h) => h.turnId === was.turnId && h.stepId !== undefined && (h.seq === was.seq || h.at === was.seq));
  return i >= 0 ? i : hits.findIndex((h) => h.turnId === was.turnId && h.stepId !== undefined);
}
