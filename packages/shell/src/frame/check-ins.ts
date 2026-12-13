// Follow-ups wisp sent on a schedule (wisp.later), as the task page draws them. A check-in the agent scheduled for itself
// (resume_later) isn't the user's words: a run of them is one strip in the place of their prompts (the owner's pick C,
// design/mockups/scheduled-checkins.html). One the user scheduled stays their bubble, without wisp's note to the agent.
// It names lazy strings (`shell.checkin.*`) for its callers' t(): their loader comes with it (strings-split.test.ts).
import '../i18n/lazy.ts';

/** A follow-up later sent: who scheduled it, when, for when, whether it ran late, and its own words. */
export interface CheckIn {
  /** 'agent' (resume_later), 'user', or another scheduler's name */
  readonly by: string;
  readonly setAt?: number | undefined;
  readonly at?: number | undefined;
  /** the times as the note to the agent said them, when only the prompt tells (a turn from before 2026-12-12) */
  readonly setClock?: string | undefined;
  readonly atClock?: string | undefined;
  readonly late: boolean;
  readonly text: string;
  /** what the agent waits on, in its words ("CI on #1502", resume_later's `waitingOn`) */
  readonly waitingOn?: string | undefined;
}

/** wisp.later's note before a follow-up's words (plugins/later/core/src/rules.rs late_note). */
const NOTE = /^\(wisp: this is the follow-up (.+?) scheduled at (.+?) for (.+?)\. Carry on from where this conversation left off\.([^)]*)\)\s*/s;

const obj = (v: unknown): Record<string, unknown> | undefined => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : undefined);
const str = (v: unknown): string | undefined => (typeof v === 'string' && v.trim() !== '' ? v.trim() : undefined);
const num = (v: unknown): number | undefined => (typeof v === 'number' && Number.isFinite(v) ? v : undefined);
const whoOf = (said: string): string => (said === 'you' ? 'agent' : said === 'the user' ? 'user' : said);

/** The prompt without wisp's note to the agent (what the follow-up itself says). */
export function withoutNote(prompt: string): string {
  const m = NOTE.exec(prompt);
  return m ? prompt.slice(m[0].length) : prompt;
}

/** The follow-up a turn carries, from `ext["wisp.later"].checkIn` (later stamps it as the turn starts), else read off
 *  the note at the head of its prompt. None: the turn isn't one later sent. */
export function checkInOf(prompt: string, by: string | undefined, ext: unknown): CheckIn | undefined {
  if (by !== 'later') return undefined;
  const c = obj(obj(obj(ext)?.['wisp.later'])?.['checkIn']);
  const m = NOTE.exec(prompt);
  if (c && typeof c['by'] === 'string') {
    const text = typeof c['text'] === 'string' && c['text'] !== '' ? c['text'] : withoutNote(prompt);
    return { by: c['by'], setAt: num(c['setAt']), at: num(c['at']), late: c['late'] === true, text, waitingOn: str(c['waitingOn']) };
  }
  if (!m) return undefined;
  return { by: whoOf(m[1] ?? ''), setClock: m[2], atClock: m[3], late: /\blate\b/.test(m[4] ?? ''), text: prompt.slice(m[0].length) };
}

/** Where a turn sits in its run of the agent's own check-ins: the run's ids in order and its place in it. */
export interface RunPlace {
  readonly ids: readonly string[];
  readonly i: number;
}

interface TurnLike {
  readonly id: string;
  readonly prompt: string;
  readonly body: { readonly by?: string | undefined; readonly ext?: unknown };
}

/** The runs of check-ins the agent scheduled for itself among the turns shown, back to back (a turn of the user's or
 *  anyone else's ends one). One alone is a run of one: it's drawn the same way, never as the user's bubble. */
export function checkInRuns(turns: readonly TurnLike[]): ReadonlyMap<string, RunPlace> {
  const out = new Map<string, RunPlace>();
  let run: string[] = [];
  const close = (): void => {
    const ids = run;
    ids.forEach((id, i) => out.set(id, { ids, i }));
    run = [];
  };
  for (const x of turns) {
    if (checkInOf(x.prompt, x.body.by, x.body.ext)?.by === 'agent') run.push(x.id);
    else close();
  }
  close();
  return out;
}

/** Minutes from `from` to `to`, rounded, at least 1 (a check-in a few seconds late isn't "0 min late"). */
export const minutesBetween = (from: number, to: number): number => Math.max(1, Math.round((to - from) / 60_000));

/** A turn as the strip reads it (task-rows.ts TurnRow). */
export interface RunTurn extends TurnLike {
  readonly started_at: number;
  readonly status?: string | undefined;
  readonly body: TurnLike['body'] & {
    readonly endedAt?: number | null | undefined;
    readonly presentation?: { readonly blocks?: readonly { readonly type: string; readonly title?: string }[] } | undefined;
  };
}

/** The next check-in the agent has scheduled on the task, from wisp.later's mirror on its row (`ext["wisp.later"].later`). */
export function nextCheckIn(sessionBody: unknown): { readonly at: number; readonly text: string; readonly waitingOn?: string | undefined } | undefined {
  const list = obj(obj(obj(sessionBody)?.['ext'])?.['wisp.later'])?.['later'];
  if (!Array.isArray(list)) return undefined;
  const mine = list.map(obj).filter((l): l is Record<string, unknown> => !!l && l['by'] === 'agent' && l['remind'] !== true && num(l['at']) !== undefined);
  const first = mine.sort((a, b) => (num(a['at']) ?? 0) - (num(b['at']) ?? 0))[0];
  return first ? { at: num(first['at']) ?? 0, text: typeof first['text'] === 'string' ? first['text'] : '', waitingOn: str(first['waitingOn']) } : undefined;
}

type T = (key: string, vars?: Readonly<Record<string, string | number>>) => string;

export interface RunViewOpts {
  readonly t: T;
  readonly clock: (at: number) => string;
  readonly now: number;
  readonly open: (id: string) => boolean;
  readonly toggle: (id: string) => void;
  /** an open row's place for its answer, inside the box (the turn portals itself there: TaskTurn.tsx) */
  readonly slot: (id: string, el: HTMLElement | undefined) => void;
  /** the next one scheduled, drawn as the run's dashed last row (only on the run the task's latest turn ends) */
  readonly next?: { readonly at: number; readonly text: string; readonly waitingOn?: string | undefined } | undefined;
}

export interface RunRow {
  readonly id: string;
  readonly time: string;
  readonly timeTitle?: string | undefined;
  readonly text: string;
  readonly result?: string | undefined;
  readonly tone: 'done' | 'now' | 'failed' | 'next';
  readonly late?: boolean | undefined;
  readonly open?: boolean | undefined;
  readonly onToggle?: (() => void) | undefined;
  readonly slot?: ((el: HTMLElement | undefined) => void) | undefined;
}

const firstLine = (s: string): string => (s.trim().split('\n')[0] ?? '').trim();
const LIVE = new Set(['running', 'starting', 'held', 'queued']);
const FAILED = new Set(['error', 'stopped', 'interrupted']);

/** The strip for one run (CheckInRun.tsx): its title and span, a row per check-in, the next one dashed. */
export function runView(ids: readonly string[], byId: (id: string) => RunTurn | undefined, o: RunViewOpts): { title: string; meta: string; rows: RunRow[]; foldLabel: string; unfoldLabel: string } {
  const { t, clock } = o;
  const turns = ids.map(byId).filter((x): x is RunTurn => x !== undefined);
  const rows: RunRow[] = turns.map((r, i) => {
    const c = checkInOf(r.prompt, r.body.by, r.body.ext);
    const live = LIVE.has(r.status ?? '');
    const failed = FAILED.has(r.status ?? '');
    const late = c?.late === true;
    const lateBy = c?.at !== undefined ? minutesBetween(c.at, r.started_at) : undefined;
    const set = c?.setAt !== undefined ? clock(c.setAt) : c?.setClock;
    const at = c?.at !== undefined ? clock(c.at) : c?.atClock;
    const hero = r.body.presentation?.blocks?.find((b) => b.type === 'hero')?.title;
    const result = live ? t('shell.checkin.now') : failed ? t('shell.checkin.stopped') : late && lateBy !== undefined ? t('shell.checkin.late', { n: lateBy }) : hero || t('shell.checkin.done');
    const last = i === turns.length - 1;
    return {
      id: r.id,
      time: clock(r.started_at),
      ...(set !== undefined && at !== undefined && { timeTitle: late && lateBy !== undefined ? t('shell.checkin.setLate', { set, at, n: lateBy }) : t('shell.checkin.set', { set, at }) }),
      text: firstLine(c?.text ?? r.prompt),
      result,
      tone: live ? 'now' : failed ? 'failed' : 'done',
      ...(late && { late: true }),
      // the last one's answer always shows under the strip; an earlier one's opens from its row, inside the box under it
      ...(!last && { open: o.open(r.id), onToggle: () => o.toggle(r.id), slot: (el: HTMLElement | undefined) => o.slot(r.id, el) }),
    };
  });
  if (o.next) rows.push({ id: 'next', time: clock(o.next.at), text: firstLine(o.next.text) || t('shell.checkin.next'), result: t('shell.checkin.nextResult'), tone: 'next' });
  const first = turns[0];
  const end = turns.at(-1);
  const from = first ? (checkInOf(first.prompt, first.body.by, first.body.ext)?.setAt ?? first.started_at) : o.now;
  const running = end !== undefined && LIVE.has(end.status ?? '');
  const to = running || !end ? o.now : (end.body.endedAt ?? end.started_at);
  const mins = minutesBetween(from, to);
  const span = running ? t('shell.checkin.spanNow', { from: clock(from), mins }) : t('shell.checkin.span', { from: clock(from), to: clock(to), mins });
  // what the agent waits on, as it last said it (the next one's, else the latest check-in's): the strip's title, the
  // count goes to the line after it; none said: the count is the title
  const waitingOn =
    o.next?.waitingOn ??
    [...turns]
      .reverse()
      .map((r) => checkInOf(r.prompt, r.body.by, r.body.ext)?.waitingOn)
      .find((w) => w !== undefined);
  const count = t(turns.length === 1 ? 'shell.checkin.title.one' : 'shell.checkin.title.other', { n: turns.length });
  return {
    title: waitingOn === undefined ? count : t('shell.checkin.waiting', { what: waitingOn }),
    meta: waitingOn === undefined ? span : t('shell.checkin.countSpan', { count: t(turns.length === 1 ? 'shell.checkin.count.one' : 'shell.checkin.count.other', { n: turns.length }), span }),
    rows,
    foldLabel: t('shell.checkin.fold'),
    unfoldLabel: t('shell.checkin.unfold'),
  };
}
