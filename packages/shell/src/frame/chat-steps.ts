// Pure conversion of a turn's event log into inline chat / transcript steps, respecting Chat mode's
// Tool calls in chat (`showAll` | `hideSuccessful` | `hideAll` | `zen`) and Show thinking settings.

import type { ToolCallVisibility } from './chat-parse.ts';
import type { TranscriptStepRow } from './TurnTranscript.tsx';

export interface RawTurnEvent {
  readonly seq: number;
  /** when it was written (ms) */
  readonly t?: number;
  readonly kind?: string;
  readonly body?: {
    readonly kind?: string;
    readonly tool?: string;
    readonly label?: string;
    readonly title?: string;
    readonly text?: string;
    readonly detail?: string;
    readonly file?: string;
    readonly output?: string;
    readonly callId?: string;
    readonly name?: string;
    /** its whole output when the step kept only its start and end (`runtime.fullOutput` reads it) */
    readonly full?: StepFull;
  };
}

/** A clipped output's whole text, kept on the server: how many lines, for "Show all N lines". */
export interface StepFull {
  readonly lines: number;
}

type Said = { readonly text: string; readonly seq: number; readonly full?: StepFull | undefined };

export interface ChatStepOpts {
  readonly chatMode: boolean;
  readonly toolCalls: ToolCallVisibility;
  readonly showThinking: boolean;
  readonly running: boolean;
  /** The final answer's text, or the ways it may be written (the raw answer, its last markdown block): the last
   *  message matching any of them is the answer itself, rendered under the steps, so it isn't shown twice in Chat mode. */
  readonly finalText?: string | readonly (string | undefined)[] | undefined;
  /** Presentation notes (appended in non-chat Transcript mode). */
  readonly notes?: string | undefined;
}

const kindOf = (e: RawTurnEvent): string => e.kind ?? e.body?.kind ?? '';

/** Text compared as words: line ends and runs of spaces don't make two messages different. */
const squash = (s: string): string => s.replace(/\s+/g, ' ').trim();

/** Matches the server's activity.rs MAX_TEXT cap (20,000 UTF-16 code units). */
const MAX_EVENT_TEXT = 20_000;

const hasFinal = (opts: ChatStepOpts): boolean =>
  (typeof opts.finalText === 'string' ? [opts.finalText] : (opts.finalText ?? [])).some((x) => !!x?.trim());

/** Zen shows no in-between messages, only the answer; but a turn still running, or one that ended with no answer (stopped,
 *  failed), has no answer to show, and the page went blank: there zen keeps the agent's latest message. */
function zenMessages(out: TranscriptStepRow[], opts: ChatStepOpts): void {
  if (!opts.chatMode || opts.toolCalls !== 'zen') return;
  const keep = opts.running || !hasFinal(opts) ? out.findLast((r) => r.kind === 'text') : undefined;
  for (let i = out.length - 1; i >= 0; i--) if (out[i]?.kind === 'text' && out[i] !== keep) out.splice(i, 1);
}

/** Drop a trailing text step if it duplicates the final rendered answer (whitespace aside, including MAX_TEXT-clipped events). */
function dropTrailingFinal(out: TranscriptStepRow[], opts: ChatStepOpts, rawLen?: number): void {
  if (!opts.chatMode || opts.running || !opts.finalText) return;
  const finals = (typeof opts.finalText === 'string' ? [opts.finalText] : opts.finalText).filter((x): x is string => !!x?.trim()).map(squash);
  const last = out.at(-1);
  if (last?.kind !== 'text' || finals.length === 0) return;
  const label = squash(last.label ?? '');
  if (!label) return;
  const clipped = (rawLen ?? (last.label ?? '').length) >= MAX_EVENT_TEXT;
  if (finals.some((f) => f === label || (clipped && f.startsWith(label)))) out.pop();
}

/** A failed call's error by the call it ends (audit F3): the call's row shows it as its output, marked failed, instead
 *  of a row of its own after a call that looked fine. Only errors that name a call of these events; the rest stay rows
 *  of their own (an older server's, or a harness that names none). */
export function errorsByCall(events: readonly RawTurnEvent[]): ReadonlyMap<string, Said> {
  const calls = new Set<string>();
  const out = new Map<string, Said>();
  for (const e of events) {
    const k = kindOf(e);
    const id = e.body?.callId;
    if (!id) continue;
    if (k === 'tool') calls.add(id);
    else if (k === 'tool_error' && calls.has(id)) out.set(id, { text: e.body?.text ?? e.body?.name ?? '', seq: e.seq, full: e.body?.full });
  }
  return out;
}

/** A turn's tool calls and failures as step rows (the task view's steps: its count, the working panel), each failed
 *  call one row carrying its error; `activity` when the turn has no events (a turn row that carries its own). */
export function turnSteps(events: readonly RawTurnEvent[], activity: readonly TranscriptStepRow[]): TranscriptStepRow[] {
  // a tool's output: on the step itself, or the tool_output that names its call
  const outputs = new Map<string, Said>();
  for (const e of events) if (kindOf(e) === 'tool_output' && e.body?.callId) outputs.set(e.body.callId, { text: e.body.text ?? '', seq: e.seq, full: e.body.full });
  const errors = errorsByCall(events);
  const ev = events.filter((e) => kindOf(e) === 'tool' || kindOf(e) === 'tool_error');
  if (!ev.length) return [...activity];
  const out: TranscriptStepRow[] = [];
  for (const e of ev) {
    if (kindOf(e) === 'tool_error') {
      if (!e.body?.callId || !errors.has(e.body.callId)) out.push(errorRow(e));
      continue;
    }
    out.push(toolRow(e, outputs, errors));
  }
  return out;
}

/** A tool call's row: its output (the event that carried it names it to Reveal, ADR-0050), or its error. */
function toolRow(e: RawTurnEvent, outputs: ReadonlyMap<string, Said>, errors: ReadonlyMap<string, Said>): TranscriptStepRow {
  const o = e.body?.callId ? outputs.get(e.body.callId) : undefined;
  const err = e.body?.callId ? errors.get(e.body.callId) : undefined;
  const said = err ?? (e.body?.output ? { text: e.body.output, seq: e.seq, full: e.body.full } : o?.text ? o : undefined);
  return {
    kind: e.body?.tool ?? 'tool',
    label: e.body?.label ?? '',
    ...(e.body?.title && { title: e.body.title }),
    ...(e.body?.detail && { detail: e.body.detail }),
    ...(e.body?.file && { file: e.body.file }),
    ...(said && { out: said.text, seq: said.seq }),
    // the tool's own event, when `seq` names its separate output or error, or it has none (Find's server hit names it)
    ...(said?.seq !== e.seq && { at: e.seq }),
    ...(said?.full && { full: said.full }),
    ...(err && { bad: true }),
    // a hand-off wisp wrote (runtime's "Delegated to …": an agent step of no call): when, to find its subagents
    ...(isHandoff(e) && e.t !== undefined && { t: e.t }),
  };
}

/** wisp's own hand-off row (runtime's `delegate`: "Delegated to a, b"): an agent step that names no call. A harness's
 *  own subagent call (Claude Code's Agent tool) has a call id. */
function isHandoff(e: RawTurnEvent): boolean {
  return e.body?.tool === 'agent' && !e.body.callId;
}

/** A failure that names no call of the turn: a row of its own (its seq names its whole text, when it has one). */
function errorRow(e: RawTurnEvent): TranscriptStepRow {
  return { kind: 'error', label: e.body?.text ?? e.body?.name ?? '', bad: true, ...(e.body?.full && { full: e.body.full, seq: e.seq }) };
}

const EMPTY_SAID: ReadonlyMap<string, Said> = new Map();

/** Extract the first non-empty trimmed line without allocating a full split('\n') array. */
const firstLine = (s: string): string => {
  let i = 0;
  const n = s.length;
  while (i < n) {
    let nl = s.indexOf('\n', i);
    if (nl < 0) nl = n;
    const line = s.slice(i, nl).trim();
    if (line.length > 0) return line.length > 90 ? `${line.slice(0, 89)}…` : line;
    i = nl + 1;
  }
  return '';
};

/** Builds the step rows for a turn's event stream (tool calls, errors, thinking, intermediate text). */
export function buildChatSteps(
  events: readonly RawTurnEvent[],
  fallbackActivity: readonly TranscriptStepRow[],
  opts: ChatStepOpts,
): TranscriptStepRow[] {
  // single pass to collect tool outputs, call-matched errors, and relevant events (was 3 full scans + eager Map/Set allocs)
  let outputs: Map<string, Said> | undefined;
  let calls: Set<string> | undefined;
  let errors: Map<string, Said> | undefined;
  const relevant: RawTurnEvent[] = [];
  for (let i = 0; i < events.length; i++) {
    const e = events[i]!;
    const k = kindOf(e);
    if (k === 'tool') {
      const id = e.body?.callId;
      if (id) (calls ??= new Set()).add(id);
      relevant.push(e);
    } else if (k === 'tool_output') {
      const id = e.body?.callId;
      if (id) (outputs ??= new Map()).set(id, { text: e.body?.text ?? '', seq: e.seq, full: e.body?.full });
    } else if (k === 'tool_error') {
      const id = e.body?.callId;
      if (id && calls?.has(id)) (errors ??= new Map()).set(id, { text: e.body?.text ?? e.body?.name ?? '', seq: e.seq, full: e.body?.full });
      relevant.push(e);
    } else if (k === 'thinking' || k === 'text') {
      relevant.push(e);
    }
  }

  if (relevant.length === 0) {
    return filterFallback(fallbackActivity, opts);
  }

  const outMap = outputs ?? EMPTY_SAID;
  const errMap = errors ?? EMPTY_SAID;
  const lastToolSeq = opts.running ? findLastOpenToolSeq(relevant, outMap, errMap) : -1;
  const out: TranscriptStepRow[] = [];
  let lastTextRawLen: number | undefined;
  for (let i = 0; i < relevant.length; i++) {
    const e = relevant[i]!;
    const k = kindOf(e);
    if (k === 'tool_error') {
      // Errors always show in every visibility mode (matches t3code); one that names its call is that call's row.
      if (e.body?.callId && errMap.has(e.body.callId)) continue;
      out.push(errorRow(e));
      continue;
    }
    if (k === 'thinking') {
      const full = (e.body?.text ?? '').trim();
      if (!full || !opts.showThinking) continue;
      if (opts.chatMode && opts.toolCalls === 'zen') continue;
      const summary = firstLine(full) || 'Thought';
      out.push({ kind: 'thinking', label: summary, out: full, seq: e.seq });
      continue;
    }
    if (k === 'text') {
      const raw = e.body?.text ?? '';
      const msg = raw.trim();
      if (!msg) continue;
      if (!opts.chatMode) continue;
      lastTextRawLen = raw.length;
      out.push({ kind: 'text', label: msg, seq: e.seq });
      continue;
    }
    // k === 'tool'
    const cid = e.body?.callId;
    const o = cid ? outMap.get(cid) : undefined;
    const failed = !!cid && errMap.has(cid);
    const active = opts.running && e.seq === lastToolSeq && !e.body?.output && !o;
    const toolKind = e.body?.tool ?? 'tool';
    // a failed call is its error's row: shown wherever errors are
    // agent steps stay in every view but Zen; wisp's own hand-offs stay in Zen too, as their subagents show on them
    // your words in the turn (an answer, a follow-up that joined it: ADR-0217) are the conversation, not a call: every
    // view but Zen shows them
    const yours = (toolKind === 'answer' || toolKind === 'ask') && opts.toolCalls !== 'zen';
    if (opts.chatMode && !failed && !yours && !(toolKind === 'agent' && (opts.toolCalls !== 'zen' || isHandoff(e))) && !keepTool(opts.toolCalls, active)) continue;
    out.push(toolRow(e, outMap, errMap));
  }

  zenMessages(out, opts);
  dropTrailingFinal(out, opts, lastTextRawLen);
  if (!opts.chatMode && opts.notes) {
    out.push({ kind: 'text', label: opts.notes });
  }
  return out;
}

function findLastOpenToolSeq(events: readonly RawTurnEvent[], outputs: ReadonlyMap<string, unknown>, errors: ReadonlyMap<string, unknown>): number {
  for (let i = events.length - 1; i >= 0; i--) {
    const e = events[i];
    // your words in the turn (an answer, a follow-up that joined it: ADR-0217) are no call under way
    if (!e || kindOf(e) !== 'tool' || e.body?.tool === 'answer' || e.body?.tool === 'ask') continue;
    const done = Boolean(e.body?.output) || (e.body?.callId ? outputs.has(e.body.callId) || errors.has(e.body.callId) : false);
    if (!done) return e.seq;
  }
  return -1;
}

function keepTool(vis: ToolCallVisibility, active: boolean): boolean {
  if (vis === 'showAll') return true;
  if (vis === 'hideSuccessful') return active;
  return false;
}

function filterFallback(activity: readonly TranscriptStepRow[], opts: ChatStepOpts): TranscriptStepRow[] {
  const out: TranscriptStepRow[] = [];
  for (const a of activity) {
    if (a.kind === 'error' || a.bad) {
      out.push(a);
    } else if (a.kind === 'thinking') {
      if (opts.showThinking && (!opts.chatMode || opts.toolCalls !== 'zen')) out.push(a);
    } else if (a.kind === 'text') {
      out.push(a);
    } else if (a.kind === 'agent') {
      if (!opts.chatMode || opts.toolCalls !== 'zen') out.push(a);
    } else if (!opts.chatMode || opts.toolCalls === 'showAll') {
      out.push(a);
    }
  }
  zenMessages(out, opts);
  dropTrailingFinal(out, opts);
  if (!opts.chatMode && opts.notes) out.push({ kind: 'text', label: opts.notes });
  return out;
}

/** An `answer` step's words in its bubble: what you typed or picked, without runtime's "You answered: " (ask.rs);
 *  an approval's ("You allowed: …", "You denied: …") reads whole, as it says which way you went. */
export function replyText(label: string): string {
  // an answer to the agent's question, or a follow-up that joined the running turn (ADR-0217)
  for (const said of ['You answered: ', 'You added: ']) if (label.startsWith(said)) return label.slice(said.length);
  return label;
}
