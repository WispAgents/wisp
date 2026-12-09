// The pure half of VirtualList: which rows to render for a scroll position, and where a row the
// reader is looking at has gone after heights change. No DOM here, so it is tested exhaustively.

/** Within this many px of the end, a transcript counts as at its tail (v1's tail.js, design/ux.md). */
export const TAIL_SLACK = 40;

export interface Range {
  /** First rendered row (inclusive). */
  readonly start: number;
  /** One past the last rendered row. */
  readonly end: number;
  /** Height of the rows above `start`: the top spacer. */
  readonly padTop: number;
  /** Height of the rows from `end` on: the bottom spacer. */
  readonly padBottom: number;
  readonly total: number;
}

/** Prefix sums: `out[i]` is the top of row `i`, `out[n]` the total height. Negative heights count as 0. */
export function offsets(heights: readonly number[]): number[] {
  const out = new Array<number>(heights.length + 1);
  out[0] = 0;
  let sum = 0;
  for (let i = 0; i < heights.length; i++) {
    sum += Math.max(0, heights[i] ?? 0);
    out[i + 1] = sum;
  }
  return out;
}

/** The last row whose top is at or above `y` (0 when there are no rows). */
export function rowAt(offs: readonly number[], y: number): number {
  const n = offs.length - 1;
  if (n <= 0) return 0;
  let lo = 0;
  let hi = n - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if ((offs[mid] ?? 0) <= y) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

/**
 * The rows that cover [scrollTop, scrollTop + viewport], plus `overscan` rows either side.
 * The spacers and the rendered rows always add up to the total height.
 */
export function computeRange(offs: readonly number[], scrollTop: number, viewport: number, overscan: number): Range {
  const n = offs.length - 1;
  const total = offs[n] ?? 0;
  if (n <= 0) return { start: 0, end: 0, padTop: 0, padBottom: 0, total };
  const view = Math.max(0, viewport);
  const top = Math.min(Math.max(0, scrollTop), Math.max(0, total - view));
  const first = rowAt(offs, top);
  // The first row whose top is at or past the viewport's bottom ends the visible run.
  let last = rowAt(offs, top + view);
  if ((offs[last] ?? 0) < top + view || last === first) last += 1;
  const start = Math.max(0, first - overscan);
  const end = Math.min(n, last + overscan);
  return { start, end, padTop: offs[start] ?? 0, padBottom: total - (offs[end] ?? total), total };
}

/** How many scroll steps ahead a moving list draws (R2-17), and at most how many viewports. */
export const LEAD_STEPS = 4;
export const LEAD_MAX_VIEWPORTS = 2;

/**
 * The window a list draws while it moves: the viewport, stretched in the direction it moves by a few of its last steps
 * (at most two viewports). R2-17: after a fling on a phone the lower half was blank for a moment: the fling outran the
 * fixed overscan in rows between two renders. At rest (no step) it is the viewport itself.
 */
export function leadWindow(scrollTop: number, viewport: number, step: number): { readonly top: number; readonly view: number } {
  const ahead = Math.min(Math.abs(step) * LEAD_STEPS, Math.max(0, viewport) * LEAD_MAX_VIEWPORTS);
  return step < 0 ? { top: scrollTop - ahead, view: viewport + ahead } : { top: scrollTop, view: viewport + ahead };
}

/** What a row not measured yet is taken to be: the mean of the rows measured (whole px, so a new measurement that
 *  moves it by a fraction doesn't re-plan every row), else the list's estimate (R3-04). */
export function rowEstimate(mean: number | undefined, estimate: number): number {
  return mean === undefined || !Number.isFinite(mean) || mean <= 0 ? estimate : Math.round(mean);
}

/** Whether a scroller is at its tail: within TAIL_SLACK px of the end. */
export function atTail(scrollTop: number, viewport: number, scrollHeight: number, slack: number = TAIL_SLACK): boolean {
  return scrollHeight - (scrollTop + viewport) <= slack;
}

export interface Anchor {
  readonly index: number;
  /** How far the viewport's top sits below the anchor row's top. */
  readonly delta: number;
}

/** Whether a list keeps the row it is on when rows change above it. A list (top-anchored: the task list) resting at
 *  its very top stays there instead (the new task shows where it goes, Needs you filling in after the list paints);
 *  a transcript (bottom-anchored) always keeps its row, so older turns paged in above don't move what is read. */
export function anchors(scrollTop: number, anchor: 'top' | 'bottom' = 'top'): boolean {
  return anchor === 'bottom' || scrollTop > 0;
}

/** The row under the top of the viewport, and how far into it the reader is. */
export function anchorAt(offs: readonly number[], scrollTop: number): Anchor {
  const index = rowAt(offs, scrollTop);
  return { index, delta: scrollTop - (offs[index] ?? 0) };
}

/** The scrollTop that puts the anchor row back where it was after the offsets changed. */
export function restoreAnchor(offs: readonly number[], anchor: Anchor): number {
  return (offs[Math.min(anchor.index, offs.length - 1)] ?? 0) + anchor.delta;
}

/** Block size (2^6 = 64) for the incremental offset index: 5,000 rows fit in 79 blocks. */
const BLOCK_SHIFT = 6;
const BLOCK_SIZE = 1 << BLOCK_SHIFT;

/**
 * Incremental prefix-sum index over row heights (O(1) height update, O(1) total height, O(N/64) offset/rowAt,
 * zero array allocations per measurement pass or estimate change).
 */
export interface OffsetIndex {
  readonly length: number;
  set(index: number, height: number): void;
  total(est: number): number;
  offsetOf(index: number, est: number): number;
  rowAt(y: number, est: number): number;
  range(scrollTop: number, viewport: number, overscan: number, est: number): Range;
  anchorAt(scrollTop: number, est: number): Anchor;
  restoreAnchor(anchor: Anchor, est: number): number;
}

export function createOffsetIndex(length: number, initial?: (index: number) => number | undefined): OffsetIndex {
  const n = Math.max(0, length);
  const blocks = (n + BLOCK_SIZE - 1) >> BLOCK_SHIFT;
  const itemH = new Float64Array(n).fill(-1);
  const bSum = new Float64Array(blocks);
  const bCnt = new Uint16Array(blocks);
  let tSum = 0;
  let tCnt = 0;
  const set = (i: number, height: number): void => {
    if (i < 0 || i >= n) return;
    const h = Math.max(0, height);
    const prev = itemH[i]!;
    if (prev === h) return;
    const b = i >> BLOCK_SHIFT;
    itemH[i] = h;
    const d = prev < 0 ? h : h - prev;
    bSum[b] = bSum[b]! + d;
    tSum += d;
    if (prev < 0) {
      bCnt[b] = bCnt[b]! + 1;
      tCnt++;
    }
  };
  if (initial) for (let i = 0; i < n; i++) { const v = initial(i); if (v !== undefined) set(i, v); }
  const total = (est: number): number => tSum + (n - tCnt) * Math.max(0, est);
  const offsetOf = (index: number, est: number): number => {
    const e = Math.max(0, est);
    const lim = Math.min(Math.max(0, index), n);
    if (lim === 0) return 0;
    if (lim === n) return tSum + (n - tCnt) * e;
    const fb = lim >> BLOCK_SHIFT;
    let s = 0;
    for (let b = 0; b < fb; b++) s += bSum[b]! + (BLOCK_SIZE - bCnt[b]!) * e;
    for (let i = fb << BLOCK_SHIFT; i < lim; i++) s += itemH[i]! >= 0 ? itemH[i]! : e;
    return s;
  };
  const rowAtIdx = (y: number, est: number): number => {
    if (n <= 0) return 0;
    const e = Math.max(0, est);
    let acc = 0;
    let b = 0;
    while (b + 1 < blocks) {
      const bh = bSum[b]! + (Math.min(BLOCK_SIZE, n - (b << BLOCK_SHIFT)) - bCnt[b]!) * e;
      if (acc + bh > y) break;
      acc += bh;
      b++;
    }
    for (let i = b << BLOCK_SHIFT, end = Math.min(n, i + BLOCK_SIZE); i < end; i++) {
      const step = itemH[i]! >= 0 ? itemH[i]! : e;
      if (i + 1 < n && acc + step <= y) acc += step;
      else return i;
    }
    return n - 1;
  };
  return {
    length: n,
    set,
    total,
    offsetOf,
    rowAt: rowAtIdx,
    range(scrollTop, viewport, overscan, est) {
      const tot = total(est);
      if (n <= 0) return { start: 0, end: 0, padTop: 0, padBottom: 0, total: tot };
      const view = Math.max(0, viewport);
      const top = Math.min(Math.max(0, scrollTop), Math.max(0, tot - view));
      const first = rowAtIdx(top, est);
      let last = rowAtIdx(top + view, est);
      if (offsetOf(last, est) < top + view || last === first) last += 1;
      const start = Math.max(0, first - overscan);
      const end = Math.min(n, last + overscan);
      return { start, end, padTop: offsetOf(start, est), padBottom: tot - offsetOf(end, est), total: tot };
    },
    anchorAt: (scrollTop, est) => { const index = rowAtIdx(scrollTop, est); return { index, delta: scrollTop - offsetOf(index, est) }; },
    restoreAnchor: (anchor, est) => offsetOf(Math.min(anchor.index, n), est) + anchor.delta,
  };
}
