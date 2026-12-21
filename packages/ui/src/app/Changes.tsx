// The Review page's files (ADR-0225; from v1 features/changes.js): a summary row (files, +/−, what it's compared with,
// how many viewed, ⋯: Expand / Collapse all, Open file…), then one row per file (its name, its folder, a word when a
// reviewer or git has one to say, +/−, Viewed, ⋯) opening in place to its diff: one block per hunk with its own head row
// (Line n, Stage / Unstage, Revert), a reviewer's note under its line, the unchanged runs between folded to a line. A
// file or hunk being reverted is hidden until the diff comes back. The list doesn't scroll itself: its page does.
import { Key } from '@zag-js/solid';
import { For, Index, Show, createEffect, createMemo, createSelector, createSignal, onCleanup, onMount, untrack, type Accessor, type JSX } from 'solid-js';
import { flag, type PartName } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import '../css/platform/android-changes.css';
import '../css/platform/ios-changes.css';
import { EnvMask } from '../content/EnvMask.tsx';
import { WithAct, type Act } from './act.tsx';
import { Menu } from '../controls/Menu.tsx';
import '../css/changes.css';

/** A row of a git diff (wisp-git's FileDiff rows): ' ', '+', '-', or '…' for a gap of `count` unchanged lines. */
export interface ChangeRow {
  readonly op: string;
  readonly text?: string;
  readonly a?: number;
  readonly b?: number;
  readonly count?: number;
}

export type StageState = 'none' | 'stage' | 'part' | 'staged';

export interface ChangeFile {
  readonly path: string;
  /** git's letter: A, M, D, R */
  readonly status: string;
  readonly add: number;
  readonly del: number;
  readonly binary: boolean;
  readonly rows: readonly ChangeRow[];
  readonly from?: string | null;
  /** the file's stage toggle (undefined: not a worktree, no staging here) */
  readonly stage?: StageState;
  /** per hunk: 'stage' while any of it is still to stage, 'unstage' once all of it is, undefined when committed */
  readonly hunkStage?: readonly ('stage' | 'unstage' | undefined)[];
  /** git's diff of a file changed in place: each hunk can be put back */
  readonly revertable: boolean;
  /** lockfiles, dist/, *.min.js: folded from auto-open and Expand all */
  readonly generated?: boolean;
  /** rows past the server's per-file cap (wisp-git's DIFF_LINES) */
  readonly more?: number;
  /** a .env file (v1 env-mask.js): its values read KEY=•••• ('hidden') until Reveal shows them ('shown') */
  readonly env?: 'hidden' | 'shown';
  /** its rows weren't sent with the list (git.changes' rowsMax): opened and near the screen, it asks `onRows` */
  readonly held?: boolean;
}

/** How many rows a file has, or about (a held file's changed lines, before its rows come). */
export const rowCount = (f: Pick<ChangeFile, 'rows' | 'held' | 'add' | 'del'>): number => (f.held ? f.add + f.del : f.rows.length);

export interface ChangesLabels {
  readonly files: (n: number) => string;
  /** what the diff is, when it isn't git's (the edits wisp saw), and the count's tooltip */
  readonly vs?: string;
  readonly vsTitle: string;
  readonly viewedOf?: string;
  readonly expandAll: string;
  readonly collapseAll: string;
  readonly openFile?: string;
  readonly part: string;
  readonly added: string;
  readonly deleted: string;
  readonly renamed: string;
  readonly staged: string;
  readonly viewed: string;
  readonly viewedTitle: (on: boolean) => string;
  /** the summary's ⋯ */
  readonly listMore: string;
  readonly more: string;
  readonly line: (n: string | number) => string;
  readonly revert: string;
  readonly revertTitle: string;
  readonly stageHunk: string;
  readonly unstageHunk: string;
  readonly unchanged: (n: number) => string;
  /** the line over a .env file's diff: what's hidden or shown, and its button */
  readonly envHidden?: (name: string) => string;
  readonly envShown?: (name: string) => string;
  readonly reveal?: string;
  readonly hide?: string;
  /** "Show N more lines" under a diff capped at rowLimit: `n` the next click shows, `left` of them still hidden (more
   *  than `n` on a diff longer than one step) */
  readonly showMore?: (n: number, left: number) => string;
  /** "Show N more files" under a list capped at fileLimit */
  readonly moreFiles?: (n: number) => string;
}

export interface ChangeNote {
  readonly id: string;
  readonly key?: string | undefined;
  readonly render: () => JSX.Element;
}

export interface CommitProps { readonly count: string; readonly countTitle: string; readonly placeholder: string; readonly onCommit: (message: string) => void }

export interface ChangesListProps {
  readonly files: readonly ChangeFile[];
  readonly labels: ChangesLabels;
  readonly open: (path: string) => boolean;
  readonly viewed: (path: string) => boolean;
  readonly onToggle: (path: string) => void;
  readonly onViewed: (path: string) => void;
  /** a held file is open and near the screen: read its rows (the list shows its place until they come) */
  readonly onRows?: (path: string) => void;
  readonly allOpen: boolean;
  readonly onAll: () => void;
  readonly onFind?: () => void;
  readonly onHunkStage?: (path: string, hunk: number, key: string, unstage: boolean) => void;
  readonly onRevertHunk?: (path: string, hunk: number, key: string) => void;
  /** Reveal (true) or Hide (false) a .env file's values */
  readonly onReveal?: (path: string, on: boolean) => void;
  /** the file's ⋯ (Revert file…, Copy path, Open in editor) */
  readonly fileMenu?: (path: string) => Act;
  /** what a reviewer said, under its line (`key`, as rowKey's: `n88`); without one, or its line not in the diff, over it */
  readonly notes?: (path: string) => readonly ChangeNote[];
  /** a word on the file's row (1 finding) */
  readonly mark?: (path: string) => { readonly label: string; readonly tone: 'bad' | 'warn' } | undefined;
  /** hunks being reverted: `path#hunk`, hidden until the diff comes back */
  readonly going?: ReadonlySet<string>;
  /** comments on lines, like a review (v1 comments.js): a + over the sign of the line under the pointer, each
   * commented line's number marked, and the card under the line it's being written on */
  readonly comment?: {
    readonly label: (row: ChangeRow) => string;
    readonly onAdd: (path: string, row: ChangeRow) => void;
    /** `n12` / `o12` → its number in the tray */
    readonly marks: (path: string) => ReadonlyMap<string, number>;
    /** the line a card is open on, and the card */
    readonly open?: { readonly path: string; readonly key: string; readonly card: JSX.Element } | undefined;
  };
  /** rows rendered initially per open file before "Show N more lines" (default 300; 0 disables capping) */
  readonly rowLimit?: number;
  /** files rendered initially before "Show N more files" (default 200; 0 disables capping) */
  readonly fileLimit?: number;
  readonly part?: PartName;
}

const DEFAULT_ROW_LIMIT = 300;
// rows each "Show more lines" adds: a 10k-line diff mounted whole in one click took ~0.5 s with one <tr> per line. Not a
// VirtualList (the 200-row rule, ADR-0011): comment cards open under their line, so rows aren't one height; stepped
// reveal bounds each mount instead, and every line is still a few clicks away
const ROW_STEP = 1000;
const DEFAULT_FILE_LIMIT = 200;
const FILE_STEP = 200;

/** a file that isn't simply changed says so in a word */
const STATUS: Readonly<Record<string, 'added' | 'deleted' | 'renamed'>> = { A: 'added', D: 'deleted', R: 'renamed' };

/** djb2 over `op + (text ?? count) + "\n"` per row, base 36: the hunk's key, as wisp-git checks it (v1 hash()). */
export function hunkKey(rows: readonly ChangeRow[]): string {
  let h = 5381;
  // per code point, its first UTF-16 unit (v1's for…of + charCodeAt(0); wisp-git hashes the same)
  for (const r of rows) for (const c of `${r.op}${r.text ?? r.count}\n`) h = ((h << 5) + h + c.charCodeAt(0)) | 0;
  return (h >>> 0).toString(36);
}

/** A diff's hunks: the runs between '…' gaps (v1 hunkRuns). `gap`: the gap row before it. */
export function hunkRuns(rows: readonly ChangeRow[]): { from: number; rows: ChangeRow[]; gap: ChangeRow | null }[] {
  const out: { from: number; rows: ChangeRow[]; gap: ChangeRow | null }[] = [];
  let h: { from: number; rows: ChangeRow[]; gap: ChangeRow | null } | null = null;
  let gap: ChangeRow | null = null;
  rows.forEach((o, i) => {
    if (o.op === '…' || o.op === 'sep') {
      h = null;
      gap = o;
      return;
    }
    if (!h) {
      h = { from: i, rows: [], gap };
      out.push(h);
      gap = null;
    }
    h.rows.push(o);
  });
  return out;
}

/** Where a hunk's change is: its first changed line (the old number for a line only removed). */
export const firstLine = (rows: readonly ChangeRow[]): string | number => {
  const o = rows.find((r) => r.op !== ' ') ?? rows[0];
  return (o?.op === '-' ? o.a : o?.b) ?? '';
};

function Path(props: { readonly path: string }): JSX.Element {
  const i = (): number => props.path.lastIndexOf('/');
  return (
    <span data-kit="cx-path">
      <span data-kit="cx-base">{props.path.slice(i() + 1)}</span>
      <Show when={i() >= 0}>
        <span data-kit="cx-dir">
          <bdi>{props.path.slice(0, i())}</bdi>
        </span>
      </Show>
    </span>
  );
}

/** `n12` / `o12`: a row's place in its file, as comments key it */
export const rowKey = (o: ChangeRow): string | undefined => {
  const n = o.op === '-' ? o.a : o.b;
  return n === undefined || o.op === '…' ? undefined : `${o.op === '-' ? 'o' : 'n'}${n}`;
};

interface LineCtx {
  readonly path: () => string;
  readonly p: ChangesListProps;
  /** true only for the row the + sits on (the pointer's, else the diff's last), O(1) via createSelector */
  readonly isAt: (o: ChangeRow) => boolean;
  readonly hover: (o: ChangeRow) => void;
  /** pre-computed comment marks for this file (evaluated once per file, not per line) */
  readonly marks: Accessor<ReadonlyMap<string, number> | undefined>;
  /** true only for the row key whose comment card is open in this file */
  readonly isOpen: (key: string) => boolean;
  readonly openCard: Accessor<JSX.Element | undefined>;
  /** the reviewer's notes on this line */
  readonly notes: (key: string) => readonly ChangeNote[] | undefined;
}

function Line(props: { readonly o: ChangeRow; readonly c?: LineCtx | undefined }): JSX.Element {
  const o = props.o;
  const kind = o.op === '+' ? 'add' : o.op === '-' ? 'del' : 'ctx';
  const key = rowKey(o);
  const lineNo = (o.op === '-' ? o.a : o.b) ?? '';
  const sign = o.op === ' ' ? '' : o.op === '-' ? '−' : '+';
  const text = o.text || ' ';
  const cm = (): ChangesListProps['comment'] => props.c?.p.comment;
  const mark = (): number | undefined => (key ? props.c?.marks()?.get(key) : undefined);
  const isOpen = (): boolean => key !== undefined && (props.c?.isOpen(key) ?? false);
  return (
    <>
      <tr data-kit="cx-line" data-op={kind} data-lit={flag(mark() !== undefined || isOpen())} onPointerEnter={() => props.c?.hover(o)}>
        {/* the number is the target on touch (v1 comments.css): there's no pointer to bring the + over the line */}
        <td data-kit="cx-no" data-cmt={flag(!!cm() && key !== undefined)} onClick={() => cm() && key !== undefined && cm()?.onAdd(props.c?.path() ?? '', o)}>
          <Show when={mark()}>{(n) => <span data-kit="cx-mark">{n()}</span>}</Show>
          {lineNo}
        </td>
        <td data-kit="cx-sign">
          {sign}
          <Show when={cm() && key !== undefined && props.c?.isAt(o)}>
            <button
              type="button"
              data-kit="cx-cmt"
              data-part="panel.changes.comment"
              aria-label={cm()?.label(o)}
              title={cm()?.label(o)}
              onClick={() => cm()?.onAdd(props.c?.path() ?? '', o)}
            >
              <Icon name="plus" size="sm" />
            </button>
          </Show>
        </td>
        <td data-kit="cx-src">{text}</td>
      </tr>
      <Show when={isOpen()}>
        <tr data-kit="cx-cmt-row">
          <td colSpan={3}>{props.c?.openCard()}</td>
        </tr>
      </Show>
      <Show when={key !== undefined && props.c?.notes(key)}>
        {(ns) => (
          <tr data-kit="cx-note-row">
            <td colSpan={3}>
              <For each={ns()}>{(n) => n.render()}</For>
            </td>
          </tr>
        )}
      </Show>
    </>
  );
}

/** The labels as they are now, each read where it's used: a caller's labels change (the edits wisp saw, then git's
 *  diff: audit E #4 kept "edits wisp saw" over git's rows, read once at mount). */
function live(labels: () => ChangesLabels): ChangesLabels {
  return new Proxy({} as ChangesLabels, { get: (_t, k) => Reflect.get(labels(), k) });
}

/** A row between two edits wisp saw (v1 changes.js `{op: 'sep'}`, blocks.css tr.sep): each is a snippet, so nothing in
 *  between is counted; a gap whose count is 0 says nothing either (audit E #10: "⋯ 0 unchanged lines"). */
const isSep = (o: ChangeRow): boolean => o.op === 'sep' || (o.op === '…' && !o.count);
const isGap = (o: ChangeRow | undefined): boolean => o !== undefined && (o.op === '…' || o.op === 'sep');

function FileDiff(props: { readonly f: ChangeFile; readonly p: ChangesListProps }): JSX.Element {
  const L = live(() => props.p.labels);
  const [extra, setExtra] = createSignal(0);
  const shownRows = createMemo((): readonly ChangeRow[] => {
    const rows = props.f.rows;
    const cap = props.p.rowLimit ?? DEFAULT_ROW_LIMIT;
    if (cap <= 0 || rows.length <= cap + extra()) return rows;
    return rows.slice(0, cap + extra());
  });
  const remaining = (): number => props.f.rows.length - shownRows().length;
  const nextStep = (): number => Math.min(ROW_STEP, remaining());
  const runs = createMemo(() => hunkRuns(shownRows()));
  // one + per diff, on the line under the pointer; before any, on the last numbered line (as v1's sat where it was left)
  const [hovered, setHovered] = createSignal<ChangeRow | undefined>();
  const last = createMemo((): ChangeRow | undefined => {
    const rows = shownRows();
    for (let i = rows.length - 1; i >= 0; i--) {
      const r = rows[i];
      if (r && rowKey(r) !== undefined) return r;
    }
    return undefined;
  });
  const isAt = createSelector<ChangeRow | undefined>(() => (props.p.comment ? (hovered() ?? last()) : undefined));
  const marks = createMemo(() => props.p.comment?.marks(props.f.path));
  const openInFile = createMemo(() => {
    const o = props.p.comment?.open;
    return o && o.path === props.f.path ? o : undefined;
  });
  // each note by its line; one whose line this diff doesn't show stands over it
  const notes = createMemo((): { readonly at: ReadonlyMap<string, readonly ChangeNote[]>; readonly over: readonly ChangeNote[] } => {
    const all = props.p.notes?.(props.f.path) ?? [];
    const at = new Map<string, ChangeNote[]>();
    if (all.length === 0) return { at, over: [] };
    const here = new Set(shownRows().map(rowKey));
    const over: ChangeNote[] = [];
    for (const n of all) {
      if (n.key === undefined || !here.has(n.key)) over.push(n);
      else at.set(n.key, [...(at.get(n.key) ?? []), n]);
    }
    return { at, over };
  });
  const isOpenRow = createSelector<string | undefined>(() => openInFile()?.key);
  const ctx: LineCtx = {
    path: () => props.f.path,
    p: props.p,
    isAt: (o) => isAt(o),
    hover: (o) => {
      if (props.p.comment && rowKey(o) !== undefined) setHovered(o);
    },
    marks,
    isOpen: (k) => isOpenRow(k),
    openCard: () => openInFile()?.card,
    notes: (k) => notes().at.get(k),
  };
  const gap = (o: ChangeRow): JSX.Element =>
    isSep(o) ? (
      <tr data-kit="cx-sep">
        <td colSpan={3} />
      </tr>
    ) : (
    <tr data-kit="cx-gap">
      <td colSpan={3}>
        <Icon name="dots" size="sm" /> {L.unchanged(o.count ?? 0)}
      </td>
    </tr>
    );
  const name = (): string => props.f.path.split(/[\\/]/).pop() ?? props.f.path;
  return (
    <div data-kit="cx-diff">
      <Show when={props.f.env}>
        {(env) => (
          <EnvMask
            part="changes.envMask"
            buttonPart="changes.envReveal"
            shown={env() === 'shown'}
            what={(env() === 'shown' ? L.envShown?.(name()) : L.envHidden?.(name())) ?? ''}
            action={(env() === 'shown' ? L.hide : L.reveal) ?? ''}
            onToggle={(show) => props.p.onReveal?.(props.f.path, show)}
          />
        )}
      </Show>
      <Show when={props.f.from}>
        {(from) => (
          <p data-kit="cx-from">
            <Icon name="arrow" size="sm" />
            <code>{from()}</code>
          </p>
        )}
      </Show>
      <For each={notes().over}>{(n) => n.render()}</For>
      <div data-kit="cx-scroll">
        <table>
          <Show
            when={props.f.revertable}
            fallback={
              <tbody>
                <For each={shownRows()}>{(o) => (o.op === '…' || o.op === 'sep' ? gap(o) : <Line o={o} c={ctx} />)}</For>
              </tbody>
            }
          >
            {/* by place, not by run: a run that grows with Show more keeps its tbody, and its rows (keyed by row) only
                add the new ones; by run, every click remounted every shown line */}
            <Index each={runs()}>
              {(h, i) => {
                const st = (): 'stage' | 'unstage' | undefined => props.f.hunkStage?.[i];
                // a hunk cut short by the row cap has no hunk Stage / Revert until all of it shows (design/side-panel.md)
                const cut = (): boolean => remaining() > 0 && i === runs().length - 1 && !isGap(props.f.rows[shownRows().length]);
                return (
                  <>
                    <Show when={h().gap}>{(g) => <tbody data-kit="cx-gapb">{gap(g())}</tbody>}</Show>
                    <tbody data-kit="cx-hunk" hidden={props.p.going?.has(`${props.f.path}#${i}`)}>
                      <tr data-kit="cx-hk-head">
                        <td colSpan={3}>
                          <div data-kit="cx-hk-bar">
                            <span>{L.line(firstLine(h().rows))}</span>
                            <Show when={!cut() && st() && props.p.onHunkStage}>
                              <button
                                type="button"
                                data-kit="cx-hk-stage"
                                data-part="panel.changes.stageHunk"
                                data-un={flag(st() === 'unstage')}
                                onClick={() => props.p.onHunkStage?.(props.f.path, i, hunkKey(h().rows), st() === 'unstage')}
                              >
                                {st() === 'unstage' ? L.unstageHunk : L.stageHunk}
                              </button>
                            </Show>
                            <Show when={!cut() && props.p.onRevertHunk}>
                              <button type="button" data-kit="cx-hk-rev" data-part="panel.changes.revertHunk" title={L.revertTitle} onClick={() => props.p.onRevertHunk?.(props.f.path, i, hunkKey(h().rows))}>
                                {L.revert}
                              </button>
                            </Show>
                          </div>
                        </td>
                      </tr>
                      <For each={h().rows}>{(o) => <Line o={o} c={ctx} />}</For>
                    </tbody>
                  </>
                );
              }}
            </Index>
          </Show>
        </table>
      </div>
      <Show when={remaining() > 0}>
        <button type="button" data-kit="cx-more" data-part="panel.changes.moreRows" onClick={() => setExtra((n) => n + ROW_STEP)}>
          {L.showMore ? L.showMore(nextStep(), remaining()) : `Show ${nextStep()} more lines`}
        </button>
      </Show>
    </div>
  );
}

// how far past the list's visible edge an open diff mounts ahead of the scroll, and a diff line's height (12.5px / 1.6)
const NEAR_PX = 600;
const LINE_PX = 20;
// a file's head row: 30 px and its border
const HEAD_PX = 31;

/** The nearest ancestor that scrolls up and down, whose edge clips what is "on screen"; found once per list (a style
 *  read per ancestor per open file cost 41 ms of a 216-file list's open, profiled) and kept while the list lives. */
const scrollers = new WeakMap<Element, Element | null>();
function scroller(el: Element): Element | null {
  const list = el.closest('[data-kit="rv-scroll"]') ?? el;
  const known = scrollers.get(list);
  if (known !== undefined) return known;
  let found: Element | null = null;
  for (let p: Element | null = list; p; p = p.parentElement) {
    const y = getComputedStyle(p).overflowY;
    if (y === 'auto' || y === 'scroll') {
      found = p;
      break;
    }
  }
  scrollers.set(list, found);
  return found;
}

/**
 * An open file's diff mounts once it comes within NEAR_PX of the list's visible edge, then stays. Expand all on 224
 * files mounted every diff in one task (75k nodes, a 1.6 s freeze of the whole app); now it mounts the few in view and
 * the rest as they're scrolled to. Until then a box of the diff's height keeps the list's length and the scrollbar
 * where they'll be. A diff already in view mounts before the first paint (no flash of the box).
 */
function NearDiff(props: { readonly f: ChangeFile; readonly p: ChangesListProps }): JSX.Element {
  const [near, setNear] = createSignal(typeof IntersectionObserver === 'undefined');
  let box: HTMLDivElement | undefined;
  let io: IntersectionObserver | undefined;
  onMount(() => {
    if (near() || !box) return;
    const root = scroller(box);
    const top = box.getBoundingClientRect().top;
    const bottom = root ? root.getBoundingClientRect().bottom : (box.ownerDocument.defaultView?.innerHeight ?? 0);
    if (top <= bottom + NEAR_PX) {
      setNear(true);
      return;
    }
    io = new IntersectionObserver(
      (entries) => {
        if (!entries.some((e) => e.isIntersecting)) return;
        io?.disconnect();
        setNear(true);
      },
      { root, rootMargin: `${NEAR_PX}px 0px` },
    );
    io.observe(box);
  });
  onCleanup(() => io?.disconnect());
  const cap = props.p.rowLimit ?? DEFAULT_ROW_LIMIT;
  const rows = (): number => (cap > 0 ? Math.min(rowCount(props.f), cap) : rowCount(props.f));
  // held and now near: its rows are asked for, its place kept until they come
  createEffect(() => near() && props.f.held && untrack(() => props.p.onRows?.(props.f.path)));
  return (
    <Show when={near() && !props.f.held} fallback={<div ref={box} data-kit="cx-wait" aria-hidden="true" style={{ '--cx-h': `${rows() * LINE_PX + 4}px` }} />}>
      <FileDiff f={props.f} p={props.p} />
    </Show>
  );
}

/** A file row's ⋯: the same button from the first frame, its menu (a machine, its effects, its items) made on the
 *  first hover, focus or press. Made at once in every row, it was half of what a 224-file list cost to open (a 51–57
 *  ms task, none without it). The press that made it lands on it: its button is in place before the pointer's down,
 *  and a bare click (no pointer or focus first) is handed on to it. */
function RowMenu(props: { readonly menu: NonNullable<ChangesListProps['fileMenu']>; readonly path: string; readonly more: string }): JSX.Element {
  const [armed, setArmed] = createSignal(false);
  // made once (per path): read inline, the prop's getter made the menu again at each read, four times a row
  const act = createMemo(() => (armed() ? props.menu(props.path) : undefined));
  let refocus = false;
  let reclick = false;
  const arm = (e: Event): void => {
    refocus = e.type === 'focus';
    // a click with no pointer or focus before it (a screen reader's, a script's): the menu's button takes it
    reclick = e.type === 'click';
    setArmed(true);
  };
  return (
    <Show
      when={armed()}
      fallback={
        <button
          type="button"
          data-kit="cx-icon"
          data-more=""
          title={props.more}
          aria-label={`${props.more} ${props.path}`}
          aria-haspopup="menu"
          aria-expanded="false"
          data-state="closed"
          onPointerEnter={arm}
          onPointerDown={arm}
          onFocus={arm}
          onClick={arm}
        >
          <Icon name="dots" />
        </button>
      }
    >
      <WithAct
        act={act()}
        render={(trigger) => (
          <button
            type="button"
            {...trigger()}
            ref={(el) => (refocus || reclick) && queueMicrotask(() => (refocus && el.focus(), reclick && el.click()))}
            data-kit="cx-icon"
            data-more=""
            title={props.more}
            aria-label={`${props.more} ${props.path}`}
          >
            <Icon name="dots" />
          </button>
        )}
      />
    </Show>
  );
}

function FileRow(props: { readonly f: ChangeFile; readonly p: ChangesListProps }): JSX.Element {
  const L = live(() => props.p.labels);
  const opens = (): boolean => !props.f.binary && rowCount(props.f) > 0;
  const isOpen = (): boolean => opens() && props.p.open(props.f.path);
  const seen = (): boolean => props.p.viewed(props.f.path);
  const stage = (): StageState | undefined => props.f.stage;
  // the file's height before it's first shown (content-visibility): its head, and open, the rows it will show
  const estimate = (): number => {
    if (!isOpen()) return HEAD_PX;
    const cap = props.p.rowLimit ?? DEFAULT_ROW_LIMIT;
    return HEAD_PX + 5 + (cap > 0 ? Math.min(rowCount(props.f), cap) : rowCount(props.f)) * LINE_PX;
  };
  return (
    <div
      data-kit="cx-file"
      data-part="changes.file"
      data-open={flag(isOpen())}
      data-viewed={flag(seen())}
      data-gone={flag(props.f.status === 'D')}
      style={{ '--cx-ih': `${estimate()}px` }}
    >
      <div data-kit="cx-head">
        <button type="button" data-kit="cx-row" aria-expanded={isOpen()} title={props.f.from ?? props.f.path} disabled={!opens()} onClick={() => props.p.onToggle(props.f.path)}>
          <span data-kit="cx-chev">
            <Show when={opens()}>
              <Icon name="chevron" size="sm" />
            </Show>
          </span>
          <Path path={props.f.path} />
        </button>
        <div data-kit="cx-acts">
          <Show when={props.p.mark?.(props.f.path)}>
            {(m) => (
              <span data-kit="cx-mark-word" data-tone={m().tone} data-part="changes.mark">
                {m().label}
              </span>
            )}
          </Show>
          <Show when={STATUS[props.f.status]}>{(k) => <span data-kit="cx-state">{L[k()]}</span>}</Show>
          <Show when={stage() === 'staged' || stage() === 'part'}>
            <span data-kit="cx-state" data-part="changes.staged">
              {stage() === 'part' ? L.part : L.staged}
            </span>
          </Show>
          <span data-kit="cx-n" data-op="add">
            {props.f.add ? `+${props.f.add}` : ''}
          </span>
          <span data-kit="cx-n" data-op="del">
            {props.f.del ? `−${props.f.del}` : ''}
          </span>
          <button
            type="button"
            data-kit="cx-viewed"
            data-part="panel.changes.viewed"
            aria-pressed={seen()}
            title={L.viewedTitle(seen())}
            aria-label={`${L.viewed} ${props.f.path}`}
            onClick={() => props.p.onViewed(props.f.path)}
          >
            <span data-kit="cx-box">
              <Icon name="check" size="sm" />
            </span>
          </button>
          <Show when={props.p.fileMenu}>{(menu) => <RowMenu menu={menu()} path={props.f.path} more={L.more} />}</Show>
        </div>
      </div>
      <Show when={isOpen()}>
        <NearDiff f={props.f} p={props.p} />
      </Show>
    </div>
  );
}

/** The commit: a one-line message (empty, the placeholder is it), how much goes, Commit; Escape or ✕ puts it away. */
export function CommitRow(props: { readonly c: CommitProps; readonly label: string; readonly cancelLabel?: string; readonly onCancel?: () => void }): JSX.Element {
  const [msg, setMsg] = createSignal('');
  const go = (): void => {
    props.c.onCommit(msg().trim() || props.c.placeholder);
    setMsg('');
  };
  return (
    <div data-kit="cx-commit" data-part="panel.changes.commit">
      <label data-kit="cx-cm-field">
        <input
          ref={(el) => props.onCancel && queueMicrotask(() => el.focus({ preventScroll: true }))}
          type="text"
          value={msg()}
          placeholder={props.c.placeholder}
          aria-label={props.c.placeholder}
          maxLength={500}
          autocomplete="off"
          onInput={(e) => setMsg(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === 'Escape' && props.onCancel) {
              e.stopPropagation();
              props.onCancel();
            }
            if (e.key === 'Enter' && !e.isComposing) {
              e.preventDefault();
              go();
            }
          }}
        />
        <span data-kit="cx-cm-n" title={props.c.countTitle}>
          {props.c.count}
        </span>
      </label>
      <Show when={props.onCancel}>
        <button type="button" data-kit="cx-icon" aria-label={props.cancelLabel} title={props.cancelLabel} onClick={() => props.onCancel?.()}>
          <Icon name="x" />
        </button>
      </Show>
      <button type="button" data-kit="cx-cm-go" onClick={go}>
        {props.label}
      </button>
    </div>
  );
}

export function ChangesList(props: ChangesListProps): JSX.Element {
  const L = live(() => props.labels);
  const add = (): number => props.files.reduce((n, f) => n + f.add, 0);
  const del = (): number => props.files.reduce((n, f) => n + f.del, 0);
  const [extraFiles, setExtraFiles] = createSignal(0);
  const visibleFiles = createMemo((): readonly ChangeFile[] => {
    const cap = props.fileLimit ?? DEFAULT_FILE_LIMIT;
    if (cap <= 0 || props.files.length <= cap + extraFiles()) return props.files;
    return props.files.slice(0, cap + extraFiles());
  });
  const moreFiles = (): number => props.files.length - visibleFiles().length;
  return (
    <section data-kit="cx" data-part={props.part ?? 'panel.changes'}>
      <div data-kit="cx-sum" data-part="panel.changes.summary">
        <span data-kit="cx-files" title={L.vsTitle}>
          {L.files(props.files.length)}
        </span>
        <span data-kit="cx-plus">+{add()}</span>
        <span data-kit="cx-minus">−{del()}</span>
        <Show when={L.vs}>
          {(v) => (
            <span data-kit="cx-vs" title={L.vsTitle}>
              {v()}
            </span>
          )}
        </Show>
        <span data-kit="cx-grow" />
        <Show when={L.viewedOf}>
          {(v) => (
            <span data-kit="cx-seen" data-part="panel.changes.viewedCount">
              {v()}
            </span>
          )}
        </Show>
        <Menu
          part="panel.changes.more"
          trigger={{ icon: 'dots', 'aria-label': L.listMore, variant: 'ghost', size: 'sm' }}
          items={[
            { value: 'all', label: props.allOpen ? L.collapseAll : L.expandAll, icon: 'expand' as const },
            ...(props.onFind && L.openFile ? [{ value: 'open', label: L.openFile, icon: 'search' as const }] : []),
          ]}
          onSelect={(v) => (v === 'open' ? props.onFind?.() : props.onAll())}
        />
      </div>
      <div data-kit="cx-list" data-part="panel.changes.list">
        <Key each={visibleFiles()} by={(f: ChangeFile) => f.path}>
          {(f) => <FileRow f={f()} p={props} />}
        </Key>
        <Show when={moreFiles() > 0}>
          <button type="button" data-kit="cx-more" data-part="panel.changes.moreFiles" onClick={() => setExtraFiles((n) => n + FILE_STEP)}>
            {L.moreFiles ? L.moreFiles(moreFiles()) : `Show ${moreFiles()} more files`}
          </button>
        </Show>
      </div>
    </section>
  );
}
