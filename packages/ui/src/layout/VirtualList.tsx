// VirtualList: any list over 200 rows (plan §5). Rows sit in normal flow between two spacers, are
// keyed by `key(item)` so a reorder moves the same DOM nodes (and their entry animations never
// replay), and are measured as they render. The list keeps what you are reading in place when a
// row above it changes height or new rows arrive; in `anchor="bottom"` (a transcript) it starts
// at the end and follows new rows while you are at the tail.
import { Key } from '@zag-js/solid';
import { batch, createComponent, createEffect, createMemo, createSignal, Index, on, onCleanup, onMount, untrack, type Accessor, type JSX } from 'solid-js';
import type { Size } from '@wisp/tokens';
import { sizeVar } from '@wisp/tokens';
import { flag, styleOf, sub, type KitProps, type Labelled, type PartName, type WithVars } from '../core/props.ts';
import { anchors, atTail, createOffsetIndex, leadWindow, rowEstimate, type Anchor, type OffsetIndex } from './virtual-math.ts';
import type { Fling } from './virtual-fling.ts';
import { virtualPhone as phonePart } from './virtual-phone-part.ts';

// a phone's half of the list (R4-01: a fling draws the rows in view first; the pull's indicator), loaded with a phone
// look's rows (virtual-phone-part.ts); the browser never fetches it
const phone = phonePart.ready;
import { inObserverPass, markObserverPass, observeSoon } from '../core/observer-scope.ts';
import { bindLater } from '../gestures/binders-part.ts';
import { useGesture } from '../gestures/use.ts';
import { useT } from '../core/i18n.tsx';

export interface VirtualListScroll {
  /** Scroll the list so row `index` is mounted in the viewport immediately. */
  readonly scrollToIndex: (index: number) => void;
}

export interface VirtualListProps<T> extends KitProps, WithVars, Labelled {
  readonly items: readonly T[];
  /** A stable identity per row: the same key keeps the same DOM node. */
  readonly key: (item: T) => string;
  readonly children: (item: Accessor<T>, index: Accessor<number>) => JSX.Element;
  /** Height in px of a row not measured yet. */
  readonly estimate?: number;
  /** Rows rendered beyond each edge of the viewport. */
  readonly overscan?: number;
  /** `bottom`: a transcript. Starts at the end and follows new rows while at the tail. */
  readonly anchor?: 'top' | 'bottom';
  /** The viewport height in px to plan for when the box has no height yet (first paint, tests). */
  readonly viewport?: number;
  /** A fixed height from the scale; otherwise it fills its parent (`grow`) or sizes by CSS. */
  readonly height?: Size;
  readonly grow?: boolean;
  /** Called when a bottom-anchored list arrives at or leaves its tail (for a *Latest* pill). */
  readonly onTailChange?: (atTail: boolean) => void;
  readonly ref?: (el: HTMLDivElement) => void;
  /** Imperative scroll control (scrollToIndex using the list's own OffsetIndex). Additive. */
  readonly scrollRef?: (ctrl: VirtualListScroll) => void;
  /** the row at this index sits a list gap below the one before it (data-gap: v1 .f-list's 2px between two task rows). Additive (2026-11-12). */
  readonly gapBefore?: (index: number) => boolean | 'section';
  /** the row of what's open beside the list (`data-current` on it; v1 painted it unlike the others). Additive. */
  readonly current?: (item: T) => boolean;
  /** runs of rows that belong together (a section: its heading and rows), each drawn as one box behind them, named
   *  `part`, so it can be measured and restyled as v1's section was (#secNeeds). Item indices, inclusive. Additive. */
  readonly groups?: readonly { readonly part: string; readonly from: number; readonly to: number }[];
  /** Pulling the list down (the phone apps only: M3 indicator / iOS refresh control, ADR-0065 step 4). The
   *  browser draws nothing for it. It sits over the rows, so it never moves what is measured. Additive. */
  readonly pull?: { readonly progress: number; readonly refreshing: boolean; readonly label: string } | undefined;
  /** Pull to refresh, the gesture (ADR-0065 step 7, design/mobile.md §A.4; the phone apps only): pulling the list
   *  down from its top past the line runs `onRefresh` (the list's reconnect: every computer now, skipping the
   *  backoff), and the list draws the pull itself. Its twin is *Reconnect* in the bar's me menu (and *Retry* on the
   *  offline bar). The browser binds nothing. Additive. */
  readonly refresh?: { readonly onRefresh: () => void; readonly refreshing: boolean; readonly label: string } | undefined;
}

interface Measured {
  /** Bumped when any height changes, so the offsets recompute. */
  readonly version: Accessor<number>;
  readonly get: (key: string) => number | undefined;
  /** The mean of the heights measured so far (undefined before the first): what a row not yet drawn is taken to be. */
  readonly mean: () => number | undefined;
  readonly observe: (el: HTMLElement, key: string) => void;
  readonly unobserve: (el: HTMLElement) => void;
  /** The list's own box: while it isn't rendered, what its rows report is ignored. */
  readonly observeBox: (el: HTMLElement) => void;
}

/** Whether scrollbars take no room (a phone's, which overlay the page): a row's width never changes with them. The
 *  phone apps' WebViews always overlay theirs, whatever pointers they have (R4-01: an emulator, a stylus or a mouse
 *  adds a fine pointer, and the list then read every row's width in each observer pass: 270–370 ms of a fling, and
 *  no rows-to-come under the spacers); elsewhere, a touch-only screen. */
const overlay: { known?: boolean; touch?: boolean } = {}; // the device's pointers don't change: asked once
export function overlayScrollbars(): boolean {
  // (the look's not kept while false: it may be set after a first list)
  return (overlay.known ||=
    /^(android|ios)$/.test(document.documentElement.dataset['platform'] ?? '') ||
    (overlay.touch ??= typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches && !matchMedia('(any-pointer: fine)').matches));
}

/** Row heights by key, fed by one ResizeObserver per list. The same observer watches the list's box: a list taken
 *  off screen (display: none: a phone's task page in front of it) reports every row at 0 px, and recording that would
 *  re-plan the window and swap its rows on every tap, then rebuild them all on Back (F-phone-8). While the box isn't
 *  rendered the heights stay what they were; rows that changed meanwhile report again when it shows. */
function useMeasured(
  beforeChange: () => void,
  onBox: (el: HTMLElement) => void = () => {},
  onHeight: (key: string, h: number) => void = () => {},
  canFlipScrollbar: () => boolean = () => true,
): Measured {
  const heights = new Map<string, number>();
  let sum = 0;
  const keys = new WeakMap<Element, string>();
  const box: { el: Element | undefined; hidden: boolean } = { el: undefined, hidden: false };
  const [version, setVersion] = createSignal(0);
  const record = (el: Element, h: number): boolean => {
    const key = keys.get(el);
    if (key === undefined) return false;
    const was = heights.get(key);
    if (was === h) return false;
    heights.set(key, h);
    sum += h - (was ?? 0);
    onHeight(key, h);
    return true;
  };
  // the rows observed now (to set aside while a re-plan's scrollbar change goes by, below)
  const rows = new Set<Element>();
  let back: Element[] = [];
  // a shown row's width now (rows all take the list's width)
  const rowWidth = (): number | undefined => {
    for (const el of rows) if (el.isConnected) return (el as HTMLElement).offsetWidth;
    return undefined;
  };
  let gone = false;
  const ro =
    typeof ResizeObserver === 'undefined'
      ? undefined
      : new ResizeObserver((entries) => {
          markObserverPass();
          inPass = true;
          try {
            measure(entries);
          } finally {
            inPass = false;
          }
        });
  // rows a re-plan mounts during the observer's own pass: observed on the next frame, not in this pass (where the
  // browser skips their first size at the rows' depth anyway, and WebKit reports the loop: QA round 2 #16, the
  // Diagnostics event list growing as it was measured). The re-plan itself is in this pass, before paint.
  let inPass = false;
  let fresh: Element[] = [];
  // R3-04: the whole pass is one batch: the list's new height (boxed) and the new heights re-plan once, after the
  // reads (the scroll position, the rows' width) are made on the layout this pass follows. Unbatched, the height re-
  // planned and drew rows first, and each read after it forced a layout of the rows just drawn (380 ms of a 2 s fling
  // on the emulator, while the compositor scrolled on into rows not drawn yet).
  const measure = (entries: readonly ResizeObserverEntry[]): void => {
    let changed = false;
    let wide: number | undefined;
    batch(() => {
      for (const e of entries) {
        if (e.target !== box.el) continue;
        // the list's own height, from the layout this pass follows (no forced layout: perf r1 #4)
        onBox(e.target as HTMLElement);
        const b = e.borderBoxSize[0];
        box.hidden = (b?.inlineSize ?? e.contentRect.width) === 0 && (b?.blockSize ?? e.contentRect.height) === 0;
      }
      if (box.hidden) return;
      beforeChange();
      for (const e of entries) if (e.target !== box.el) changed = record(e.target, e.borderBoxSize[0]?.blockSize ?? e.contentRect.height) || changed;
      if (!changed) return;
      // the re-plan is made here, before paint (a frame later, the rows above the reader and a streaming tail jumped);
      // only probe rowWidth() when the list is short enough for a scrollbar to appear/disappear — reading offsetWidth
      // after batch() on a long list forced a synchronous reflow on every desktop scroll/measurement pass
      wide = overlayScrollbars() || !canFlipScrollbar() ? undefined : rowWidth();
      setVersion((v) => v + 1);
    });
    // ...but the heights it set can take the list's scrollbar away (or bring it): with a scrollbar that takes room
    // (a desktop's classic one; a phone's overlays never do, so a phone never reads it) every row is then a little
    // wider, in this same pass, and the browser skips those changes at the rows' depth: WebKit's "ResizeObserver loop
    // completed with undelivered notifications" (QA round 1 #16, round 2 #15). The rows step out of the observer until
    // the next frame, which measures them again; what shows is right meanwhile (they're in the flow), only the spacers
    // wait that frame for a width-only change.
    // (the rows' own width: the scrollbar may be the list's, or a scroller's it sits in, as in the sidebar)
    if (!changed || wide === undefined || rowWidth() === wide) return;
    if (!back.length)
      requestAnimationFrame(() => {
        const now = back;
        back = [];
        if (!gone) for (const el of now) if (el.isConnected && rows.has(el)) ro?.observe(el);
      });
    for (const el of rows) {
      ro?.unobserve(el);
      back.push(el);
    }
  };
  onCleanup(() => {
    gone = true;
    ro?.disconnect();
  });
  return {
    version,
    get: (key) => heights.get(key),
    mean: () => (heights.size > 0 ? sum / heights.size : undefined),
    observe: (el, key) => {
      keys.set(el, key);
      rows.add(el);
      // (or another kit observer's: a list mounted by what that one started, audit B #4)
      if (!inPass && !inObserverPass()) return void ro?.observe(el);
      if (!fresh.length)
        requestAnimationFrame(() => {
          const now = fresh;
          fresh = [];
          if (!gone) for (const r of now) if (r.isConnected && rows.has(r)) ro?.observe(r);
        });
      fresh.push(el);
    },
    unobserve: (el) => {
      rows.delete(el);
      ro?.unobserve(el);
    },
    observeBox: (el) => {
      box.el = el;
      // its border box: a scrollbar coming or going changes its content box only, which (shallower than the rows) the
      // same pass would skip too (#15). A list mounted during another observer's pass is measured from the next frame,
      // where its box and rows are delivered together (core/observer-scope.ts, audit B #4)
      observeSoon(() => ro?.observe(el, { box: 'border-box' }), () => !gone && el.isConnected);
    },
  };
}

interface Scroller {
  readonly attach: (el: HTMLDivElement) => void;
  readonly boxEl: () => HTMLDivElement | undefined;
  readonly scrollTop: Accessor<number>;
  /** the last scroll's step, px (+ down) */
  readonly step: Accessor<number>;
  readonly viewportH: Accessor<number>;
  readonly onScroll: () => void;
  /** Note the row under the viewport's top before something changes heights (`top`: a scrollTop already read). */
  readonly remember: (top?: number) => void;
  /** the list's box as its ResizeObserver reported it: the viewport's height from that pass */
  readonly boxed: (el: HTMLElement) => void;
  /** a phone's fling state (virtual-phone.ts) */
  readonly fling: Fling;
  /** Scroll to row `index` immediately using the list's OffsetIndex and mount its window synchronously. */
  readonly scrollToIndex: (index: number) => void;
}

/** Layout state for one measurement/item revision: incremental OffsetIndex + current estimate. */
interface LayoutState {
  readonly idx: OffsetIndex;
  readonly est: number;
}

/** Scroll position, the tail rule and the anchor row, for one list. */
function useScroller<T>(props: VirtualListProps<T>, layout: Accessor<LayoutState>, indexOf: (key: string) => number): Scroller {
  const box: { el: HTMLDivElement | undefined } = { el: undefined };
  const bottom = (): boolean => props.anchor === 'bottom';
  const [scrollTop, setScrollTop] = createSignal(0);
  // the last scroll's step (px, + down): a moving list draws ahead of where it goes (leadWindow, R2-17)
  const [step, setStep] = createSignal(0);
  const [viewportH, setViewportH] = createSignal(props.viewport ?? 600);
  let hasBoxH = false;
  const [following, setFollowing] = createSignal(bottom());
  // What the reader is looking at, by key: survives inserts above it as well as height changes.
  // (`top`: where its row sat then, so a list from the top moves by what that row moved, not to a position read when)
  const anchor: { at: { key: string; delta: number; top: number } | undefined } = { at: undefined };
  const fling: Fling = {};

  const remember = (top?: number): void => {
    if (!box.el) return;
    const at = top ?? box.el.scrollTop;
    if (!anchors(at, bottom() ? 'bottom' : 'top')) return void (anchor.at = undefined);
    const { idx, est } = untrack(layout);
    const a: Anchor = idx.anchorAt(at, est);
    const item = props.items[a.index];
    anchor.at = item === undefined ? undefined : { key: props.key(item), delta: a.delta, top: idx.offsetOf(a.index, est) };
  };
  const scrollTo = (el: HTMLDivElement, y: number): void => {
    el.scrollTop = y;
    setScrollTop(el.scrollTop);
  };
  const scrollToIndex = (index: number): void => {
    const el = box.el;
    const { idx, est } = untrack(layout);
    if (!el || index < 0 || index >= idx.length) return;
    const view = el.clientHeight || untrack(viewportH);
    const y = Math.min(Math.max(0, idx.offsetOf(index, est) - view / 2), Math.max(0, idx.total(est) - view));
    anchor.at = undefined;
    batch(() => {
      setStep(0);
      setScrollTop(y);
    });
    el.scrollTop = y;
    remember(el.scrollTop);
  };
  // Geometry is read once, before the batch renders the new rows: a read after them would force a reflow on every
  // scroll frame (F-phone-8: 60 ms a frame on a 4× slowed phone with 4,000 tasks).
  const onScroll = (): void => {
    const el = box.el;
    if (!el) return;
    // a phone: the anchor's correction a fling put off is applied here (virtual-phone.ts)
    const p = phone();
    const top = p ? p.scrolled(fling, el, (shift) => scrollTo(el, el.scrollTop + shift)) : el.scrollTop;
    const isBottom = bottom();
    const view = hasBoxH && !isBottom ? untrack(viewportH) : el.clientHeight;
    const tail = isBottom ? atTail(top, view || viewportH(), el.scrollHeight) : undefined;
    batch(() => {
      setStep(top - scrollTop());
      setScrollTop(top);
      if (!hasBoxH && view > 0) setViewportH(view);
      if (tail === undefined || tail === following()) return;
      setFollowing(tail);
      props.onTailChange?.(tail);
    });
    remember(top);
  };

  // After the rows or their heights change: follow the tail, or put the anchor row back.
  createEffect(
    on(
      layout,
      ({ idx, est }) => {
        const el = box.el;
        if (!el) return;
        if (bottom() && following()) return scrollTo(el, el.scrollHeight);
        const a = anchor.at;
        // by the key → index map (built once per change of items): this runs after every measurement pass and scroll
        // frame, where a findIndex over 5,000 rows was the list's own top cost (perf audit 2026-11-18 #14)
        const index = a ? indexOf(a.key) : -1;
        if (!a || index < 0) return;
        if (!bottom()) {
          // a list from the top moves only by what its anchor row moved (R4-01): a row drawn below the reader moves
          // nothing, so nothing is read; the scrollTop it read before (its scroll event, a frame or a long task ago
          // while a fling goes on in the compositor) put the reader back there, against the fling, after a forced layout
          const nowTop = idx.offsetOf(index, est);
          const moved = nowTop - a.top;
          if (Math.abs(moved) <= 0.5) return;
          anchor.at = { ...a, top: nowTop };
          // a phone's fling: the next scroll event takes it (virtual-phone.ts)
          if (phone()?.defer(fling, moved)) return;
          return scrollTo(el, el.scrollTop + moved);
        }
        const want = idx.restoreAnchor({ index, delta: a.delta }, est);
        if (Math.abs(el.scrollTop - want) > 0.5) scrollTo(el, want);
      },
      { defer: true },
    ),
  );

  onMount(() => {
    if (overlayScrollbars() || props.refresh || props.pull) void phonePart.load().catch(() => undefined);
    const el = box.el;
    if (!el) return;
    // a list from the top takes its height from the first layout (the list's ResizeObserver pass, before paint: `boxed`):
    // read here, mid render, it forced the whole page's first layout (perf r1 #4: 109 ms of the first screen at 4×). A
    // list from the bottom scrolls to its end now, as before.
    if (!bottom() && typeof ResizeObserver !== 'undefined') return;
    if (el.clientHeight > 0) setViewportH(el.clientHeight);
    if (bottom()) scrollTo(el, el.scrollHeight);
  });

  /** the list's box as its ResizeObserver saw it: its height now (layout is fresh in that pass) */
  const boxed = (el: HTMLElement): void => {
    if (el.clientHeight > 0) {
      hasBoxH = true;
      if (el.clientHeight !== viewportH()) setViewportH(el.clientHeight);
    }
  };
  return { attach: (el) => (box.el = el), boxEl: () => box.el, scrollTop, step, viewportH, onScroll, remember, boxed, fling, scrollToIndex };
}

export function VirtualList<T>(props: VirtualListProps<T>): JSX.Element {
  const part = (): PartName => props.part ?? 'ui.virtual-list';
  // The observer calls back only after mount, by which time `scroller` and `indexed` exist.
  const measured = useMeasured(
    // a list from the top: the scroll position the last scroll event read (R3-04): read from the list here, in the
    // observer's pass, it forced a style and layout of the rows the pass before drew (355 ms of a 2 s fling on the
    // emulator). A transcript reads its own (a programmatic scroll in this frame has no scroll event yet; it pins the
    // reader's place to the pixel).
    () => scroller.remember(props.anchor === 'bottom' ? undefined : untrack(scroller.scrollTop)),
    (el) => scroller.boxed(el),
    (key, h) => {
      const { indexOf, idx } = untrack(indexed);
      const i = indexOf(key);
      if (i >= 0) idx.set(i, h);
    },
    () => {
      const el = scroller.boxEl();
      if (!el || el.clientHeight <= 0 || el.scrollHeight <= el.clientHeight) return true;
      // overlay scrollbar on desktop (e.g. macOS): takes 0px of width, so rows never change width with it
      if (el.offsetWidth === el.clientWidth) return false;
      // classic scrollbar owned by this list: can only appear/disappear when total height is near viewport height
      const { idx, est } = untrack(layout);
      return idx.total(est) <= el.clientHeight * 2;
    },
  );
  // incremental OffsetIndex + key array built once per change of items (no props.key calls in measurement passes);
  // key → index Map is built lazily on first lookup so structural updates at scrollTop 0 skip 5k Map inserts
  const indexed = createMemo(() => {
    const items = props.items;
    const n = items.length;
    const keys = new Array<string>(n);
    const idx = createOffsetIndex(n, (i) => {
      const k = props.key(items[i]!);
      keys[i] = k;
      return measured.get(k);
    });
    let map: Map<string, number> | undefined;
    const indexOf = (key: string): number => {
      if (!map) {
        map = new Map<string, number>();
        for (let i = 0; i < n; i++) map.set(keys[i]!, i);
      }
      return map.get(key) ?? -1;
    };
    return { indexOf, idx };
  });
  const rowH = createMemo(() => {
    measured.version();
    return rowEstimate(measured.mean(), props.estimate ?? 36);
  });
  // emits a fresh reference whenever items change or any measured height changes (O(1) per height update)
  const layout = createMemo<LayoutState>(() => {
    measured.version();
    return { idx: indexed().idx, est: rowH() };
  });
  const scroller = useScroller(props, layout, (key) => indexed().indexOf(key));
  // R4-01: a phone's fling draws the rows in view first (virtual-phone.ts); the browser's list draws as before
  const [eased, setEased] = createSignal(0);
  const range = createMemo(
    () => {
      eased();
      const { idx, est } = layout();
      const w = leadWindow(scroller.scrollTop(), scroller.viewportH(), scroller.step());
      const full = idx.range(w.top, w.view, props.overscan ?? 6, est);
      const p = phone();
      return p ? p.plan(scroller.fling, full, () => idx.range(scroller.scrollTop(), scroller.viewportH(), 0, est), () => setEased((v) => v + 1)) : full;
    },
    undefined,
    // a step that changes no row leaves the rows as they are
    { equals: (a, b) => a.start === b.start && a.end === b.end && a.padTop === b.padTop && a.padBottom === b.padBottom && a.total === b.total },
  );
  const visible = createMemo(() => props.items.slice(range().start, range().end));
  const [pulled, setPulled] = createSignal(0);
  const t = useT();
  const pullGesture = useGesture(
    'list.pull',
    (el, host) => bindLater((b) => b.bindPull(el, { host, onRefresh: () => props.refresh?.onRefresh(), onProgress: setPulled, refreshing: () => props.refresh?.refreshing === true })),
    () => [{ label: t('gesture.reconnect'), run: () => props.refresh?.onRefresh() }],
  );
  const pullView = (): { readonly progress: number; readonly refreshing: boolean; readonly label: string } | undefined =>
    props.pull ?? (props.refresh ? { progress: pulled(), refreshing: props.refresh.refreshing, label: props.refresh.label } : undefined);

  const row = (item: Accessor<T>, i: Accessor<number>): JSX.Element => {
    // memoize the absolute index so scrolling by 1 row (start+1, i-1) leaves unchanged visible rows untouched
    const absIndex = createMemo(() => range().start + i());
    return (
      <div
        role="listitem"
        data-kit="virtual-row"
        data-part={sub(part(), 'row')}
        data-gap={((g) => (g === 'section' ? 'section' : g ? '' : undefined))(props.gapBefore?.(absIndex()))}
        data-current={props.current?.(item()) ? '' : undefined}
        ref={(el) => {
          measured.observe(el, props.key(item()));
          onCleanup(() => measured.unobserve(el));
        }}
      >
        {props.children(item, absIndex)}
      </div>
    );
  };

  return (
    <div
      ref={(el) => {
        scroller.attach(el);
        measured.observeBox(el);
        if (props.refresh) pullGesture(el);
        props.ref?.(el);
        props.scrollRef?.({ scrollToIndex: scroller.scrollToIndex });
      }}
      id={props.id}
      role="list"
      aria-label={props['aria-label']}
      aria-labelledby={props['aria-labelledby']}
      data-kit="virtual-list"
      data-part={part()}
      data-anchor={props.anchor ?? 'top'}
      data-grow={flag(props.grow)}
      onScroll={() => scroller.onScroll()}
      // --k-vl-row: a row's height as planned, so a phone's spacers can draw rows-to-come where a fling outruns the
      // rows drawn (R3-04; platform/android.css, ios.css); a touch screen's only, so the browser's list is as it was
      style={styleOf({ '--k-vl-h': props.height === undefined ? undefined : sizeVar(props.height), '--k-vl-row': overlayScrollbars() ? `${rowH()}px` : undefined }, props.vars)}
    >
      {/* the pull's indicator is the phone half's (the browser draws none): it shows from the pull's first move */}
      {((p, v) => (p && v ? createComponent(p.PullRefresh, { progress: v.progress, refreshing: v.refreshing, label: v.label, part: sub(part(), 'pull') }) : null))(phone(), pullView())}
      <div data-kit="virtual-spacer" aria-hidden="true" style={{ height: `${range().padTop}px` }} />
      <Key each={visible()} by={(item: T) => props.key(item)}>
        {row}
      </Key>
      <div data-kit="virtual-spacer" aria-hidden="true" style={{ height: `${range().padBottom}px` }} />
      <Index each={props.groups ?? []}>
        {(g) => {
          const box = createMemo(
            () => {
              const { idx, est } = layout();
              const top = idx.offsetOf(g().from, est);
              const end = idx.offsetOf(g().to + 1, est);
              return { top, height: Math.max(0, end - top) };
            },
            undefined,
            { equals: (a, b) => a.top === b.top && a.height === b.height },
          );
          return <div data-kit="virtual-group" data-part={g().part} aria-hidden="true" style={{ top: `${box().top}px`, height: `${box().height}px` }} />;
        }}
      </Index>
    </div>
  );
}

export interface EachProps<T> {
  readonly items: readonly T[];
  readonly key: (item: T) => string;
  readonly children: (item: Accessor<T>, index: Accessor<number>) => JSX.Element;
  readonly fallback?: JSX.Element;
}

/**
 * A keyed list without virtualization, for lists under 200 rows: renders no element of its own.
 * Rows are kept by key, so a reorder or an updated item never re-creates a node.
 */
export function Each<T>(props: EachProps<T>): JSX.Element {
  return (
    <Key each={props.items} by={(item: T) => props.key(item)} fallback={props.fallback}>
      {(item, i) => props.children(item, i)}
    </Key>
  );
}
