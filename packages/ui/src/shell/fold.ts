// A foldable held open (design/mobile.md §A.3: its hinge is never under a pane's edge): where the hinge is, from the
// Viewport Segments API, and the list's column that ends at it. Pure; the phone frame (Frame.tsx) measures and applies.

export interface Rect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

/** the shell's narrowest list (settings-decls SIDE_MIN) */
const LIST_MIN = 220;
/** v1 clampW's room for the task, and M3's: on a foldable the task's screen is never narrower than this */
const TASK_MIN = 320;

/** The gap between a foldable's two segments (side by side or stacked); undefined on one screen. */
export function hingeOf(segments: readonly Rect[] | null | undefined): Rect | undefined {
  if (!segments || segments.length !== 2) return undefined;
  const [a, b] = segments;
  if (!a || !b) return undefined;
  if (b.x >= a.x + a.width) return { x: a.x + a.width, y: Math.min(a.y, b.y), width: b.x - (a.x + a.width), height: Math.max(a.height, b.height) };
  if (b.y >= a.y + a.height) return { x: Math.min(a.x, b.x), y: a.y + a.height, width: Math.max(a.width, b.width), height: b.y - (a.y + a.height) };
  return undefined;
}

/** The list's column ending at a vertical hinge, the task starting past it: list on one screen and task on the other.
 *  `left` is where the list's column starts (past the rail). None for a stacked hinge (tabletop: one pane per screen
 *  isn't side by side), or when either screen would be too narrow for its pane: then the list keeps its own width. */
export function foldBeside(o: { readonly hinge: Rect | undefined; readonly left: number; readonly win: number }): { list: number; gap: number } | undefined {
  const h = o.hinge;
  if (!h || h.height < h.width) return undefined;
  const list = Math.round(h.x - o.left);
  const gap = Math.max(0, Math.round(h.width));
  if (list < LIST_MIN || o.win - (h.x + gap) < TASK_MIN) return undefined;
  return { list, gap };
}
