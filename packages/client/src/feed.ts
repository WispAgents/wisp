// The chat feed (ADR-0221): a turn's steps → its items (the reducer, §1) → the rows every frontend draws (the
// projection, §3), plus the live text that streams before a block is stored (§2). A port of
// plugins/runtime/api/src/feed_{reduce,project}.rs and core/src/live.rs, checked against the same goldens
// size-ok: one port of three Rust modules kept side by side so a golden diff points at one file
// (plugins/runtime/core/tests/goldens/feed/): change one side, change the other in the same PR.
//
// Pure up to `createTurnFeed`, which holds one turn's reducer: a batch of events touches the items it names, and the
// rows are drawn again once per batch (never per event), keeping the object of every row that didn't change so a
// keyed list moves nothing.

import { computed, signal, type Readable } from './signals.ts';

// ---------- the shapes (plugins/runtime/api/bindings/runtime/{Item,Row,…}.ts, with numbers for u64/i64) ----------

export type ItemKind = 'text' | 'thinking' | 'tool' | 'subagent' | 'ask' | 'blocked' | 'error' | 'notice';
export type ItemStatus = 'streaming' | 'running' | 'done' | 'failed' | 'interrupted';
export type ToolKind = 'read' | 'edit' | 'run' | 'search' | 'web' | 'agent' | 'plan' | 'tool' | 'wait' | 'ask' | 'answer' | 'background';
export type Tone = 'info' | 'warn' | 'danger';

export interface ItemOut {
  readonly text: string;
  readonly seq: number;
  readonly env?: boolean;
  readonly full?: { readonly lines: number; readonly [k: string]: unknown };
}

export interface FeedItem {
  readonly id: number;
  readonly kind: ItemKind;
  readonly status: ItemStatus;
  readonly t: number;
  readonly end?: number;
  readonly tool?: ToolKind;
  readonly label?: string;
  readonly title?: string;
  readonly detail?: string;
  readonly file?: string;
  readonly call?: string;
  readonly parent?: string;
  readonly via?: 'harness' | 'wisp';
  readonly text?: string;
  readonly out?: ItemOut;
  readonly tone?: Tone;
}

export type Density = 'quiet' | 'detailed';
export interface FeedPrefs {
  readonly density?: Density;
  /** a finished turn keeps its thoughts as rows */
  readonly thinking?: boolean;
  /** the items the reader opened in this turn: it never folds under them */
  readonly opened?: readonly number[];
}

export type RowKind = 'prose' | 'answer' | 'thinking' | 'group' | 'tool' | 'edits' | 'subagent' | 'ask' | 'blocked' | 'error' | 'notice' | 'worked' | 'now';
export interface Count {
  readonly tool: ToolKind;
  readonly n: number;
}
export interface FeedRow {
  readonly id: number;
  readonly kind: RowKind;
  readonly status: ItemStatus;
  readonly items: readonly number[];
  readonly counts?: readonly Count[];
  readonly failed?: number;
  readonly t: number;
  readonly end?: number;
  readonly children?: readonly FeedRow[];
}

/** A step as the runtime stores it (`model::Step`): its `seq`, `t` and the activity's fields, `kind` among them. */
export interface FeedStep {
  readonly seq: number;
  readonly t: number;
  readonly kind: string;
  readonly [k: string]: unknown;
}

/** How a turn ended for its open items: `finished` closes them, `cut` (stopped, failed) interrupts them. */
export type TurnEnd = 'finished' | 'cut';

// ---------- the reducer (api/src/feed_reduce.rs) ----------

const RANK: Readonly<Record<ItemStatus, number>> = { streaming: 0, running: 1, done: 2, interrupted: 2, failed: 3 };
export const isOpen = (s: ItemStatus): boolean => s === 'streaming' || s === 'running';

/** The status after `next`: never backwards, `interrupted` only from open, nothing out of `failed` or `interrupted`. */
export function mergeStatus(had: ItemStatus, next: ItemStatus): ItemStatus {
  if (had === 'failed' || had === 'interrupted') return had;
  if (next === 'interrupted' && !isOpen(had)) return had;
  return RANK[next] >= RANK[had] ? next : had;
}

type Mut<T> = { -readonly [K in keyof T]: T[K] };
interface Closing {
  readonly seq: number;
  readonly t: number;
  readonly out: ItemOut;
  readonly failed: boolean;
}

const str = (v: unknown): string | undefined => (typeof v === 'string' ? v : undefined);
const nonEmpty = (v: unknown): string | undefined => (typeof v === 'string' && v !== '' ? v : undefined);
function outOf(text: string, seq: number, env: boolean, full: unknown): ItemOut {
  const o: Mut<ItemOut> = { text, seq };
  if (env) o.env = true;
  if (full !== undefined && full !== null) o.full = full as ItemOut['full'] & object;
  return o;
}

/** One turn's items, built step by step, in any order: the same steps give the same items. */
export class FeedReducer {
  readonly #items = new Map<number, Mut<FeedItem>>();
  #sorted: number[] | undefined = [];
  readonly #seen = new Set<number>();
  readonly #calls = new Map<string, number>();
  readonly #waiting = new Map<string, Closing[]>();
  #ended: { how: TurnEnd; at: number } | undefined;

  static from(steps: Iterable<FeedStep>, end?: { readonly how: TurnEnd; readonly at: number }): FeedReducer {
    const r = new FeedReducer();
    for (const s of steps) r.apply(s);
    if (end) r.finish(end.how, end.at);
    return r;
  }

  /** The items, oldest first. */
  items(): FeedItem[] {
    this.#sorted ??= [...this.#items.keys()].sort((a, b) => a - b);
    return this.#sorted.map((id) => this.#items.get(id)!);
  }

  get(id: number): FeedItem | undefined {
    return this.#items.get(id);
  }

  get size(): number {
    return this.#items.size;
  }

  /** Takes one step; the ids of the items it opened or changed. */
  apply(step: FeedStep): number[] {
    if (this.#seen.has(step.seq)) return [];
    this.#seen.add(step.seq);
    const { seq, t } = step;
    switch (step.kind) {
      case 'text':
        return this.#open(textItem(seq, t, 'text', str(step['text']) ?? ''));
      case 'thinking':
        return this.#open(textItem(seq, t, 'thinking', str(step['text'])));
      case 'notice': {
        const it = textItem(seq, t, 'notice', str(step['text']) ?? '');
        const tone = str(step['tone']);
        if (tone) it.tone = tone as Tone;
        return this.#open(it);
      }
      case 'blocked':
        return this.#open({ id: seq, kind: 'blocked', status: 'failed', t, label: str(step['tool']) ?? '', detail: str(step['detail']) ?? '' });
      case 'tool':
        return this.#tool(step);
      case 'tool_output':
        return this.#closing(str(step['callId']) ?? '', { seq, t, out: outOf(str(step['text']) ?? '', seq, step['env'] === true, step['full']), failed: false });
      case 'tool_error': {
        const out = outOf(str(step['text']) ?? '', seq, false, step['full']);
        const call = nonEmpty(step['callId']);
        if (call) return this.#closing(call, { seq, t, out, failed: true });
        return this.#open({ id: seq, kind: 'error', status: 'failed', t, label: str(step['name']) ?? '', end: t, out });
      }
      default:
        return [];
    }
  }

  /** The turn ended: what's still open closes, and so does any call that comes later. The ids it closed. */
  finish(how: TurnEnd, at: number): number[] {
    this.#ended = { how, at };
    const open = this.items().filter((i) => isOpen(i.status)).map((i) => i.id);
    for (const id of open) this.#closeOpen(id, how, at);
    // a call the stop killed says so as an error ("Exit code 137"): it was cut, not failed (QA #4)
    if (how === 'cut')
      for (const it of this.#items.values())
        if (killed(it)) {
          it.status = 'interrupted';
          open.push(it.id);
        }
    return open;
  }

  #tool(step: FeedStep): number[] {
    const { seq, t } = step;
    const named = (str(step['tool']) ?? 'tool') as ToolKind;
    // wisp's own "Waiting on subagents" (`subagent_results`) is a wait, not a subagent (QA #2, #9)
    const tool: ToolKind = named === 'agent' && str(step['label']) === WAITING_ON_SUBAGENTS ? 'wait' : named;
    const kind: ItemKind = tool === 'agent' ? 'subagent' : tool === 'ask' || tool === 'answer' ? 'ask' : 'tool';
    const call = nonEmpty(step['callId']);
    const output = str(step['output']);
    // run once reported, or nothing can ever close it: done now
    const done = output !== undefined || call === undefined || kind === 'ask';
    const it: Mut<FeedItem> = { id: seq, kind, status: done ? 'done' : 'running', t, tool, label: str(step['label']) ?? '' };
    for (const k of ['title', 'detail', 'file'] as const) {
      const v = str(step[k]);
      if (v !== undefined) it[k] = v;
    }
    const parent = nonEmpty(step['parent']);
    if (parent) it.parent = parent;
    if (kind === 'subagent') it.via = call ? 'harness' : 'wisp';
    if (output !== undefined) it.out = outOf(output, seq, false, step['full']);
    if (done) it.end = t;
    if (call) it.call = call;
    const changed = this.#open(it);
    if (call) {
      // the first call to name an id keeps it: a harness that repeats one (a bug) pairs by arrival
      if (!this.#calls.has(call)) this.#calls.set(call, seq);
      for (const w of this.#waiting.get(call) ?? []) this.#close(seq, w);
      this.#waiting.delete(call);
    }
    if (this.#ended) this.#closeOpen(seq, this.#ended.how, this.#ended.at);
    return changed;
  }

  #open(item: Mut<FeedItem>): number[] {
    if (!this.#items.has(item.id)) this.#sorted = undefined;
    this.#items.set(item.id, item);
    return [item.id];
  }

  #closing(call: string, c: Closing): number[] {
    const id = this.#calls.get(call);
    if (id !== undefined) {
      this.#close(id, c);
      return [id];
    }
    const w = this.#waiting.get(call);
    if (w) w.push(c);
    else this.#waiting.set(call, [c]);
    return [];
  }

  /** Of several closings, the error wins over an output and, between two of a kind, the later step. */
  #close(id: number, c: Closing): void {
    const it = this.#items.get(id);
    if (!it) return;
    const next: ItemStatus = c.failed ? 'failed' : 'done';
    const had = it.out?.seq;
    const hadFailed = it.status === 'failed' && had !== undefined && had !== id;
    const take = hadFailed && !c.failed ? false : !hadFailed && c.failed ? true : had === undefined || had === id || c.seq > had;
    if (take) {
      it.out = c.out;
      it.end = c.t;
    }
    // a real end that comes after the turn closed it as interrupted replaces that guess
    it.status = it.status === 'interrupted' ? next : mergeStatus(it.status, next);
    // ... unless it's the stop's own kill, after a cut end
    if (this.#ended?.how === 'cut' && killed(it)) it.status = 'interrupted';
  }

  #closeOpen(id: number, how: TurnEnd, at: number): void {
    const it = this.#items.get(id);
    if (!it || !isOpen(it.status)) return;
    it.status = mergeStatus(it.status, how === 'finished' ? 'done' : 'interrupted');
    it.end = Math.max(at, it.t);
  }
}

/** The words a ```wisp block says, in order: its titles, markdown, summaries and questions ('' when none parses). */
export function blockWords(text: string): string {
  const start = text.indexOf('```wisp');
  if (start < 0) return '';
  const body = text.slice(start + 7);
  const end = body.indexOf('```');
  let v: unknown;
  try {
    v = JSON.parse((end < 0 ? body : body.slice(0, end)).trim());
  } catch {
    return '';
  }
  const blocks = (v as { blocks?: unknown } | null)?.blocks;
  if (!Array.isArray(blocks)) return '';
  const out: string[] = [];
  for (const b of blocks as Record<string, unknown>[]) for (const k of ['title', 'summary', 'text', 'question']) if (typeof b[k] === 'string' && b[k].trim() !== '') out.push(b[k].trim());
  return out.join(' ');
}

/** `text` up to its first ```wisp fence (a block being written): what a live answer shows of it (QA #8). */
export function withoutBlocks(text: string): string {
  let at = 0;
  for (const line of text.split(/(?<=\n)/)) {
    if (line.trimStart().startsWith('```wisp')) return text.slice(0, at).trimEnd();
    at += line.length;
  }
  return text;
}

/** The verbs a harness labels a call with as it starts ("Reading", or Claude Code's own imperative "Run the tests"),
 *  and how they read once it ended (QA #3, r2). */
const PAST: Readonly<Record<string, string>> = {
  Reading: 'Read', Editing: 'Edited', Writing: 'Wrote', Searching: 'Searched', Fetching: 'Fetched',
  Listing: 'Listed', Deleting: 'Deleted', Finding: 'Found', Counting: 'Counted', Running: 'Ran', Using: 'Used',
  Creating: 'Created', Delegating: 'Delegated', Checking: 'Checked', Updating: 'Updated', Waiting: 'Waited',
  Planning: 'Planned', Asking: 'Asked', Run: 'Ran', Search: 'Searched', Wait: 'Waited', Print: 'Printed',
  Count: 'Counted', Check: 'Checked', Show: 'Showed', List: 'Listed', Find: 'Found', Create: 'Created',
  Write: 'Wrote', Install: 'Installed', Build: 'Built', Make: 'Made', Get: 'Got', Fetch: 'Fetched', Test: 'Tested',
  Add: 'Added', Remove: 'Removed', Delete: 'Deleted', Update: 'Updated', Start: 'Started', Read: 'Read', Stop: 'Stopped',
  Kill: 'Killed', Copy: 'Copied', Move: 'Moved', Rename: 'Renamed', Execute: 'Executed', Compile: 'Compiled',
  Verify: 'Verified', Look: 'Looked', View: 'Viewed', Inspect: 'Inspected', Clean: 'Cleaned', Format: 'Formatted',
  Lint: 'Linted', Use: 'Used', Try: 'Tried', Generate: 'Generated', Download: 'Downloaded', Clone: 'Cloned',
  Commit: 'Committed', Push: 'Pushed', Pull: 'Pulled', Fix: 'Fixed', Sleep: 'Slept', Echo: 'Echoed',
  Display: 'Displayed', Edit: 'Edited', Apply: 'Applied', Confirm: 'Confirmed', Compare: 'Compared', Rerun: 'Reran',
  Launch: 'Launched', Query: 'Queried', Grep: 'Grepped', Validate: 'Validated', Call: 'Called', Send: 'Sent',
  Save: 'Saved', Load: 'Loaded', Parse: 'Parsed', Extract: 'Extracted', Prepare: 'Prepared', Explore: 'Explored',
  Analyze: 'Analyzed', Review: 'Reviewed', Printing: 'Printed', Showing: 'Showed', Installing: 'Installed',
  Building: 'Built', Testing: 'Tested', Adding: 'Added', Removing: 'Removed', Looking: 'Looked',
  Inspecting: 'Inspected', Fixing: 'Fixed', Committing: 'Committed', Pushing: 'Pushed', Cloning: 'Cloned',
  Downloading: 'Downloaded', Generating: 'Generated', Verifying: 'Verified', Compiling: 'Compiled',
  Executing: 'Executed', Viewing: 'Viewed', Starting: 'Started', Stopping: 'Stopped', Copying: 'Copied',
  Moving: 'Moved',
};

/** A call's label as it reads now: "Reading a.ts" while it runs, "Read a.ts" once it ended. */
/** The file-changing verbs, as a failed call says it didn't happen. */
const UNDONE: Readonly<Record<string, string>> = { Editing: 'edit', Edit: 'edit', Writing: 'write', Write: 'write', Creating: 'create', Create: 'create', Deleting: 'delete', Delete: 'delete' };

export function settledLabel(label: string, status: ItemStatus): string {
  if (isOpen(status)) return label;
  const sp = label.indexOf(' ');
  // a file change that failed never happened: "Couldn't edit a.ts", not "Edited a.ts" in red (QA r4)
  const undone = status === 'failed' ? UNDONE[sp < 0 ? label : label.slice(0, sp)] : undefined;
  if (undone !== undefined) return `Couldn't ${undone}${sp < 0 ? '' : label.slice(sp)}`;
  const past = PAST[sp < 0 ? label : label.slice(0, sp)];
  return past === undefined ? label : past + (sp < 0 ? '' : ` ${laterVerbs(label.slice(sp + 1))}`);
}

/** The verbs that start the label's later clauses ("…, grep TODOs and run tests") in the past too (QA r3: only the
 *  first one was): a word after a comma, "and" or "then" that the table knows as a verb. */
function laterVerbs(rest: string): string {
  let clause = false;
  return rest
    .split(' ')
    .map((w) => {
      const c = w.charAt(0);
      const past = clause && c !== '' && c === c.toLowerCase() && c !== c.toUpperCase() ? PAST[c.toUpperCase() + w.slice(1)] : undefined;
      clause = w.endsWith(',') || w === 'and' || w === 'then' || w === '&&' || w === ';';
      return past === undefined ? w : past.toLowerCase();
    })
    .join(' ');
}

/** wisp's `subagent_results` output (`{"reports":[{subagent, state, text, …}]}`) as one line per subagent, so its
 *  call opens to words, not JSON (QA #9); `undefined` when it isn't that. */
export function waitReports(text: string): string | undefined {
  if (!text.trimStart().startsWith('{')) return undefined;
  let v: unknown;
  try {
    v = JSON.parse(text);
  } catch {
    return undefined;
  }
  const reports = (v as { reports?: unknown } | null)?.reports;
  if (!Array.isArray(reports)) return undefined;
  return reports
    .map((r: Record<string, unknown>) => {
      const name = typeof r['subagent'] === 'string' ? r['subagent'] : typeof r['id'] === 'string' ? r['id'] : 'subagent';
      // a task's state: review and done both read as done; failed and stopped as they are
      const state = r['done'] === false ? 'still running' : r['state'] === 'failed' || r['state'] === 'stopped' ? r['state'] : 'done';
      // its words before any ```wisp block, on one line (QA r2: each report's whole final message, fence included)
      const raw = typeof r['text'] === 'string' ? r['text'] : typeof r['error'] === 'string' ? r['error'] : '';
      // a report that is only a block says what its block says (QA r3: "task-b (done)", its "beta" lost)
      const before = withoutBlocks(raw);
      const said = (before.trim() === '' ? blockWords(raw) : before).replace(/\s+/g, ' ').trim();
      return `${name} (${state})${said ? `: ${said}` : ''}`;
    })
    .join('\n\n');
}

/** The label every harness gives wisp's `subagent_results` call. */
export const WAITING_ON_SUBAGENTS = 'Waiting on subagents';

/** A call that failed because a stop killed it: a kill's exit (130, 137, 143) or the harness saying you interrupted it. */
function killed(i: FeedItem): boolean {
  if ((i.kind !== 'tool' && i.kind !== 'subagent') || i.status !== 'failed') return false;
  const t = (i.out?.text ?? '').trim();
  return ['Exit code 130', 'Exit code 137', 'Exit code 143'].some((k) => t.startsWith(k)) || t.includes('interrupted by user');
}

function textItem(seq: number, t: number, kind: ItemKind, text: string | undefined): Mut<FeedItem> {
  const it: Mut<FeedItem> = { id: seq, kind, status: 'done', t, end: t };
  if (text !== undefined) it.text = text;
  return it;
}

// ---------- the projection (api/src/feed_project.rs) ----------

const isCall = (i: FeedItem): boolean => i.kind === 'tool' || i.kind === 'subagent';
/** A call a fold may hide: not failed, not cut. */
const fine = (i: FeedItem): boolean => i.status !== 'failed' && i.status !== 'interrupted';

type MRow = Mut<FeedRow> & { items: number[]; counts?: Count[]; children?: FeedRow[] };

function row(kind: RowKind, i: FeedItem): MRow {
  const r: MRow = { id: i.id, kind, status: i.status, items: [i.id], t: i.t };
  if (i.end !== undefined) r.end = i.end;
  return r;
}

function counts(calls: readonly FeedItem[]): Count[] {
  const out: { tool: ToolKind; n: number }[] = [];
  for (const i of calls) {
    if (i.kind === 'thinking' || i.kind === 'text') continue;
    const tool = i.tool ?? 'tool';
    // a harness's wait line ("Waiting on 2 background tasks") shows, but is neither a tool nor an action (v1 R3-09)
    if (tool === 'wait' || tool === 'background') continue;
    const c = out.find((x) => x.tool === tool);
    if (c) c.n += 1;
    else out.push({ tool, n: 1 });
  }
  return out;
}

const maxOf = (xs: readonly (number | undefined)[]): number | undefined => {
  let m: number | undefined;
  for (const x of xs) if (x !== undefined && (m === undefined || x > m)) m = x;
  return m;
};

/** wisp's hand-off ("Delegated to …", via wisp) is written while the harness's call that asked for it (wisp's
 *  `delegate` tool, read as an agent call) still runs: one delegation, one row. Each hand-off joins the newest agent
 *  call of the harness with no subagent steps of its own, opened before it and not ended before it. Hand-off → call. */
function handoffs(top: readonly FeedItem[], children: ReadonlyMap<number, readonly FeedItem[]>): Map<number, number> {
  const out = new Map<number, number>();
  for (const w of top) {
    if (w.kind !== 'subagent' || w.via !== 'wisp') continue;
    let call: FeedItem | undefined;
    for (const c of top) {
      if (c.kind !== 'subagent' || c.via !== 'harness' || c.id >= w.id || children.has(c.id)) continue;
      if (c.end !== undefined && c.end < w.t) continue;
      if (!call || c.id > call.id) call = c;
    }
    if (call) out.set(w.id, call.id);
  }
  return out;
}

/** What you added while it worked (the runtime's join), not an answer to something it asked. */
const added = (i: FeedItem): boolean => i.kind === 'ask' && (i.label?.startsWith('You added: ') ?? false);

/** The rows of one turn's items (oldest first). `running`: the turn hasn't ended. */
export function project(items: readonly FeedItem[], running: boolean, prefs: FeedPrefs = {}): FeedRow[] {
  const density = prefs.density ?? 'quiet';
  const opened = prefs.opened ?? [];
  const subagents = new Map<string, number>();
  for (const i of items) if (i.kind === 'subagent' && i.call !== undefined) subagents.set(i.call, i.id);
  const children = new Map<number, FeedItem[]>();
  const top: FeedItem[] = [];
  for (const i of items) {
    const s = i.parent === undefined ? undefined : subagents.get(i.parent);
    if (s !== undefined && s !== i.id) {
      const k = children.get(s);
      if (k) k.push(i);
      else children.set(s, [i]);
    } else top.push(i);
  }
  // wisp's hand-off joins the row of the harness's call that asked for it (handoffs below): one delegation, one row
  const joined = handoffs(top, children);
  const joins = new Map<number, number[]>();
  for (const [w, c] of joined) {
    const j = joins.get(c);
    if (j) j.push(w);
    else joins.set(c, [w]);
  }
  if (joined.size > 0) {
    const kept = top.filter((i) => !joined.has(i.id));
    top.length = 0;
    top.push(...kept);
  }
  const quiet = density === 'quiet';
  const counted = joined.size > 0 ? items.filter((i) => !joined.has(i.id)) : items;
  const nowRow = running && quiet && top.length > 0 ? nowOf(counted) : undefined;
  // the call under way is said on the `now` line only, never also in a group above it (QA #1)
  const underWay = nowRow?.items[0];
  if (underWay !== undefined) {
    const n = top.findIndex((i) => i.id === underWay && i.kind === 'tool' && isOpen(i.status));
    if (n >= 0) top.splice(n, 1);
  }

  // Quiet only (Detailed draws every call on its own row): not an edit; a failed or cut one too while the turn runs
  const groups = (i: FeedItem, run: boolean): boolean => quiet && i.kind === 'tool' && i.tool !== 'edit' && (run || fine(i));

  const own = (i: FeedItem, nest: boolean): MRow => {
    const r = row(i.kind === 'text' ? 'prose' : i.kind, i);
    const w = joins.get(i.id);
    if (w) r.items.push(...w);
    const kids = nest && i.kind === 'subagent' ? children.get(i.id) : undefined;
    if (kids) {
      const c = rows(kids, isOpen(i.status), false);
      if (c.length > 0) r.children = c;
    }
    return r;
  };

  const flush = (group: FeedItem[], out: FeedRow[]): void => {
    const first = group[0];
    if (!first) return;
    const r = row('group', first);
    r.items = group.map((i) => i.id);
    r.counts = counts(group);
    const failed = group.filter((i) => i.status === 'failed').length;
    if (failed > 0) r.failed = failed;
    r.status = group.some((i) => isOpen(i.status)) ? 'running' : 'done';
    const end = isOpen(r.status) ? undefined : maxOf(group.map((i) => i.end));
    if (end === undefined) delete r.end;
    else r.end = end;
    out.push(r);
    group.length = 0;
  };

  const folded = (its: readonly FeedItem[], nest: boolean): FeedRow[] | undefined => {
    let last = -1;
    for (let n = its.length - 1; n >= 0; n--) if (isCall(its[n]!)) { last = n; break; }
    if (last < 0) return undefined;
    const work = its.slice(0, last + 1);
    // the thoughts after the last call belong to the work too: only the prose is the answer (QA #2)
    let tail = last + 1;
    while (tail < its.length && its[tail]!.kind === 'thinking') tail++;
    const thoughts = its.slice(last + 1, tail);
    const answer = its.slice(tail);
    const worked: MRow = {
      id: 0,
      kind: 'worked',
      status: its.some((i) => i.status === 'interrupted') ? 'interrupted' : 'done',
      items: [],
      t: its[0]!.t,
    };
    // the failed calls are drawn on their own rows below it: it doesn't count what it doesn't hold (QA r2)
    const end = maxOf(work.map((i) => i.end ?? i.t));
    if (end !== undefined) worked.end = end;
    const held: FeedItem[] = [];
    const edits: FeedItem[] = [];
    const shown: FeedRow[] = [];
    // long prose written before any of the work it folds: above the Worked line, where it was (QA r2)
    const before: FeedRow[] = [];
    for (const i of [...work, ...thoughts]) {
      // a thought is kept only when asked (QA #5)
      if (i.kind === 'thinking') {
        if (prefs.thinking) worked.items.push(i.id);
      } else if (i.kind === 'text') {
        if ([...(i.text ?? '')].length >= LONG_PROSE) (held.length === 0 && edits.length === 0 && shown.length === 0 ? before : shown).push(row('prose', i));
        else worked.items.push(i.id);
      } else if (i.kind === 'tool' && fine(i) && i.tool === 'edit') edits.push(i);
      else if (i.kind === 'tool' && fine(i)) {
        worked.items.push(i.id);
        held.push(i);
      } else shown.push(own(i, nest));
    }
    // what it says it did is what it holds (QA #2)
    const cs = counts(held);
    if (cs.length > 0) worked.counts = cs;
    // keyed by the first item it folds, never by one drawn on its own row (`0`: it folds nothing)
    worked.id = worked.items[0] ?? 0;
    // a fold that holds no call says nothing ("Worked 7s · 0 actions" over thoughts, an only-edits turn or a failed
    // call: QA r3): what it would hold stays in its place, a row each
    const loose = [...work, ...thoughts].filter((i) => worked.items.includes(i.id)).map((i) => row(i.kind === 'thinking' ? 'thinking' : 'prose', i));
    const out: FeedRow[] = [...before, ...(held.length === 0 ? loose : [worked])];
    const firstEdit = edits[0];
    if (firstEdit) {
      const r = row('edits', firstEdit);
      r.items = edits.map((i) => i.id);
      // files, not calls: two edits to one file are "Edited 1 file" (QA r2)
      r.counts = [{ tool: 'edit', n: new Set(edits.map((i) => i.file ?? '')).size }];
      const e = maxOf(edits.map((i) => i.end));
      if (e === undefined) delete r.end;
      else r.end = e;
      out.push(r);
    }
    out.push(...shown);
    for (const i of answer) {
      if (i.kind === 'thinking' && !prefs.thinking) continue;
      out.push(i.kind === 'text' ? row('answer', i) : i.kind === 'thinking' ? row('thinking', i) : own(i, nest));
    }
    return out;
  };

  // a finished turn you wrote into while it ran: what you added stays where you said it, each stretch between folds by
  // itself, and the agent's reply to it (its first words after yours, its last before your next) is never in a fold
  const stretches = (its: readonly FeedItem[], nest: boolean): FeedRow[] | undefined => {
    if (!its.some(added)) return undefined;
    const out: FeedRow[] = [];
    let afterYou = false;
    let left = its;
    for (;;) {
      const next = left.findIndex(added);
      const part = next < 0 ? left : left.slice(0, next);
      const says = part.findIndex((i) => i.kind === 'text');
      // the one thing it said before it set to work stays above that work
      const only = part.filter((i) => i.kind === 'text').length === 1;
      const first = (afterYou || only) && says >= 0 && !part.slice(0, says).some(isCall) ? says : -1;
      let last = -1;
      for (let n = part.length - 1; n >= 0; n--) if (part[n]!.kind === 'text') { last = n; break; }
      // the turn's own answer is after its last call already
      if (last === first || (next < 0 && last >= 0 && !part.slice(last).some(isCall))) last = -1;
      const work = part.filter((_, n) => n !== first && n !== last);
      if (first >= 0) out.push(row('prose', part[first]!));
      out.push(...(folded(work, nest) ?? work.filter((i) => i.kind !== 'thinking' || prefs.thinking).map((i) => own(i, nest))));
      if (last >= 0) out.push(row('prose', part[last]!));
      if (next < 0) return out;
      out.push(own(left[next]!, nest));
      afterYou = true;
      left = left.slice(next + 1);
    }
  };

  function rows(its: readonly FeedItem[], run: boolean, nest: boolean): FeedRow[] {
    const isOpened = its.some((i) => opened.includes(i.id));
    if (!run && !isOpened && density === 'quiet') {
      const f = stretches(its, nest) ?? folded(its, nest);
      if (f) return f;
    }
    const out: FeedRow[] = [];
    const group: FeedItem[] = [];
    its.forEach((i, n) => {
      if (groups(i, run)) {
        group.push(i);
        return;
      }
      // a running Quiet turn's thought never splits its group (QA r2 #2): with Show thinking it joins the group it
      // sits in (opens with it, counts as nothing), else it isn't drawn; the one being written is the working line's
      if (i.kind === 'thinking' && run && quiet) {
        const open = isOpen(i.status);
        if (prefs.thinking && group.length > 0 && !open) group.push(i);
        if (!prefs.thinking || group.length > 0 || open) return;
      }
      flush(group, out);
      if (i.kind === 'thinking') {
        if (!(run && !quiet) && !prefs.thinking) return;
        const r = row('thinking', i);
        const end = its[n + 1]?.t ?? (run ? undefined : i.end);
        if (end === undefined) delete r.end;
        else r.end = end;
        out.push(r);
      } else if (i.kind === 'text') out.push(row('prose', i));
      else out.push(own(i, nest));
    });
    flush(group, out);
    return out;
  }

  const out = rows(top, running, true);
  if (nowRow) out.push(nowRow);
  return out;
}

/** Prose this long (characters) written before a finished Quiet turn's last call stays on its own row (owner, QA A). */
export const LONG_PROSE = 500;

/** A running Quiet turn's last line: its newest open item (else its newest call, else its newest item), every call. */
function nowOf(counted: readonly FeedItem[]): MRow {
  const calls = counted.filter(isCall);
  let newest: FeedItem | undefined;
  for (let n = counted.length - 1; n >= 0 && !newest; n--) if (isOpen(counted[n]!.status)) newest = counted[n];
  newest ??= calls.at(-1) ?? counted.at(-1);
  const now: MRow = { id: 0, kind: 'now', status: 'running', items: newest ? [newest.id] : [], t: counted[0]?.t ?? 0 };
  const cs = counts(calls);
  if (cs.length > 0) now.counts = cs;
  return now;
}

// ---------- live text (core/src/live.rs → the `live` notice) ----------

/** One live frame: keep `offset` UTF-16 units of the block's text, then append `text`. */
export interface LiveFrame {
  readonly key: string;
  readonly thinking?: boolean;
  /** the turn's last stored step when the block began */
  readonly after: number;
  readonly offset: number;
  readonly text: string;
  readonly end?: boolean;
}

export interface LiveBlock {
  readonly key: string;
  readonly thinking: boolean;
  readonly after: number;
  readonly text: string;
  readonly ended: boolean;
  /** when its first frame came (this computer's clock): a thought before the answer ends when the answer begins */
  readonly at?: number;
}

/** A block after `frame`: JavaScript strings count UTF-16 units, as the server's offsets do. A frame that skips past
 *  what's held (one was missed) keeps what's held and waits for the stored step. */
export function spliceLive(had: LiveBlock | undefined, f: LiveFrame): LiveBlock {
  const text = had?.text ?? '';
  const next = f.offset <= text.length ? text.slice(0, f.offset) + f.text : text;
  return { key: f.key, thinking: f.thinking === true, after: f.after, text: next, ended: (had?.ended ?? false) || f.end === true, at: had?.at ?? Date.now() };
}

/** The turn id of a live block (`<turn>:<n>`). */
export const liveTurn = (key: string): string => key.slice(0, key.lastIndexOf(':'));

// ---------- one turn's feed ----------

export interface TurnFeed {
  /** steps, in any order and repeats included: once per batch, not per step */
  push(steps: readonly FeedStep[]): void;
  /** the turn ended (`how`, at `at` ms) */
  end(how: TurnEnd, at: number): void;
  /** the frames of this turn's live text */
  live(frames: readonly LiveFrame[]): void;
  /** an item by id: a new object only when that item changed */
  item(id: number): FeedItem | undefined;
  /** every item's id, oldest first */
  ids(): number[];
  /** the rows for `prefs` */
  rows(prefs: Readable<FeedPrefs>): Readable<readonly FeedRow[]>;
  /** the live block being written, until its stored step lands */
  readonly streaming: Readable<LiveBlock | undefined>;
  /** bumps once per batch that changed an item */
  readonly version: Readable<number>;
  readonly running: Readable<boolean>;
}

/** Rows equal by value: the same keys, statuses, items, counts and times (children too). */
function sameRow(a: FeedRow, b: FeedRow): boolean {
  if (a.id !== b.id || a.kind !== b.kind || a.status !== b.status || a.t !== b.t || a.end !== b.end || (a.failed ?? 0) !== (b.failed ?? 0)) return false;
  if (a.items.length !== b.items.length || a.items.some((x, n) => x !== b.items[n])) return false;
  const ac = a.counts ?? [];
  const bc = b.counts ?? [];
  if (ac.length !== bc.length || ac.some((c, n) => c.tool !== bc[n]?.tool || c.n !== bc[n]?.n)) return false;
  const ak = a.children ?? [];
  const bk = b.children ?? [];
  return ak.length === bk.length && ak.every((c, n) => sameRow(c, bk[n]!));
}

/** The new rows, each kept as the object it was when it didn't change (a keyed list then moves nothing). */
export function keepRows(prev: readonly FeedRow[], next: readonly FeedRow[]): readonly FeedRow[] {
  const had = new Map(prev.map((r) => [`${r.kind}:${r.id}`, r]));
  let same = prev.length === next.length;
  const out = next.map((r, n) => {
    const p = had.get(`${r.kind}:${r.id}`);
    const kept = p && sameRow(p, r) ? p : r;
    if (kept !== prev[n]) same = false;
    return kept;
  });
  return same ? prev : out;
}

/** One turn's feed: its reducer, its items' versions and its live text. `running`: the turn's own state. */
export function createTurnFeed(turnId: string, running: Readable<boolean>): TurnFeed {
  const r = new FeedReducer();
  const version = signal(0);
  const streaming = signal<LiveBlock | undefined>(undefined);
  // an item handed out keeps its object until it changes: the reducer mutates, so a changed one is copied
  const shown = new Map<number, FeedItem>();
  let lastSeq = 0;
  const settle = (): void => {
    // a block ended and its stored step is in: the stored step is the value now
    const b = streaming();
    if (b && b.ended && lastSeq > b.after) streaming(undefined);
  };
  const feed: TurnFeed = {
    push(steps) {
      let changed = false;
      for (const s of steps) {
        for (const id of r.apply(s)) {
          shown.delete(id);
          changed = true;
        }
        if (s.seq > lastSeq) lastSeq = s.seq;
      }
      if (changed) version(version() + 1);
      settle();
    },
    end(how, at) {
      const ids = r.finish(how, at);
      for (const id of ids) shown.delete(id);
      if (ids.length > 0) version(version() + 1);
      const b = streaming();
      if (b) streaming(undefined);
    },
    live(frames) {
      let b = streaming();
      for (const f of frames) {
        if (liveTurn(f.key) !== turnId) continue;
        b = spliceLive(b && b.key === f.key ? b : undefined, f);
      }
      streaming(b);
      settle();
    },
    item(id) {
      let it = shown.get(id);
      if (it === undefined) {
        const now = r.get(id);
        if (now === undefined) return undefined;
        it = { ...now };
        shown.set(id, it);
      }
      return it;
    },
    ids() {
      return r.items().map((i) => i.id);
    },
    rows(prefs) {
      let prev: readonly FeedRow[] = [];
      return computed(() => {
        version();
        prev = keepRows(prev, project(r.items(), running(), prefs()));
        return prev;
      });
    },
    streaming,
    version,
    running,
  };
  return feed;
}
