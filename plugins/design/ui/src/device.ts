// A note on a device (ADR-0188), DOM-free: a Pin, Area or Shot made on a simulator's screen becomes the same note
// message the page's script sends for a web app (model.ts pinOf reads both), with the device's accessibility element
// in place of the DOM's: its type, label and id. Places come in as fractions of the screen as seen; the note keeps
// them in points, like the accessibility tree.
import type { DeviceShownMark } from '@wisp/ui';
import type { AxNode, DeviceInfo } from './commands.ts';
import type { PinKind, PinState, Rect } from './model.ts';

export interface Frac {
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
}

/** Every element with a frame, depth first. */
export function axFlat(tree: readonly AxNode[] | undefined): AxNode[] {
  const out: AxNode[] = [];
  const walk = (n: AxNode, depth: number): void => {
    if (depth > 64 || out.length > 5000) return;
    if (n.frame) out.push(n);
    for (const c of n.children ?? []) walk(c, depth + 1);
  };
  for (const n of tree ?? []) walk(n, 0);
  return out;
}

/** The screen's size in points as seen: the application's frame (the first element), or nothing. */
export function axScreen(tree: readonly AxNode[] | undefined): { width: number; height: number } | undefined {
  const f = tree?.[0]?.frame;
  return f && f.width > 0 && f.height > 0 ? { width: f.width, height: f.height } : undefined;
}

const area = (n: AxNode): number => (n.frame ? n.frame.width * n.frame.height : Infinity);
// the app, or a layout that fills the whole screen (Android's root FrameLayout): never what a mark means
const isRoot = (n: AxNode, screen?: { width: number; height: number }): boolean =>
  n.type === 'Application' || n.type === 'Window' || (!!screen && !!n.frame && n.frame.x <= 0 && n.frame.y <= 0 && n.frame.width >= screen.width && n.frame.height >= screen.height);

/** The element under a point (points): the smallest one holding it, the application itself never. */
export function axAt(tree: readonly AxNode[] | undefined, x: number, y: number): AxNode | undefined {
  let best: AxNode | undefined;
  const screen = axScreen(tree);
  for (const n of axFlat(tree)) {
    const f = n.frame;
    if (!f || isRoot(n, screen) || f.width <= 0 || f.height <= 0) continue;
    if (x < f.x || y < f.y || x > f.x + f.width || y > f.y + f.height) continue;
    if (!best || area(n) < area(best)) best = n;
  }
  return best;
}

/**
 * An element's words: its label or value, else its first labelled child's (Android's Compose keeps a button's text in
 * a child node).
 */
export function axText(n: AxNode, depth = 0): string {
  const own = (n.AXLabel || n.AXValue || '').trim();
  if (own || depth > 3) return own;
  for (const c of n.children ?? []) {
    const t = axText(c, depth + 1);
    if (t) return t;
  }
  return '';
}

/** What an element is called in a note: `Button "Back"`, `StaticText "Simple pricing"`, or its type alone. */
export function axName(n: AxNode): string {
  const what = axText(n).replace(/\s+/g, ' ').trim();
  const kind = n.type || n.role_description || 'element';
  return what ? `${kind} "${what.length > 60 ? `${what.slice(0, 59)}…` : what}"` : kind;
}

/** The elements wholly inside a box (points), the smallest first, a few. */
export function axInside(tree: readonly AxNode[] | undefined, r: { x: number; y: number; w: number; h: number }): string[] {
  const screen = axScreen(tree);
  return axFlat(tree)
    .filter((n) => {
      const f = n.frame;
      return !!f && !isRoot(n, screen) && f.width > 0 && f.x >= r.x && f.y >= r.y && f.x + f.width <= r.x + r.w && f.y + f.height <= r.y + r.h && !!axText(n);
    })
    .sort((a, b) => area(a) - area(b))
    .slice(0, 6)
    .map(axName);
}

/** Where a device's notes say they were made: `iPhone 17 · iOS 27.2`. */
export const deviceWhere = (d: Pick<DeviceInfo, 'name' | 'os'>): string => `${d.name} · ${d.os}`;

/**
 * The note message for a mark on a device: `pin` (an element), `area` (a box) or `shot` (the whole screen), with
 * `shot` the screenshot (a PNG data URL), when there's one. `screen` is the size in points as seen.
 */
export function deviceNote(
  kind: 'pin' | 'area' | 'shot',
  mark: Frac,
  screen: { width: number; height: number },
  tree: readonly AxNode[] | undefined,
  device: Pick<DeviceInfo, 'name' | 'os'>,
  shot?: string,
  turn = 0,
  screenTurn = 0,
): Record<string, unknown> {
  // the tree upright under a turned screen (iPhone's home screen): find the element where the mark is in the tree
  const up = turnOf(screenTurn);
  const m = up === 0 ? mark : spin(mark, up);
  const pt = { x: m.x * screen.width, y: m.y * screen.height, w: m.w * screen.width, h: m.h * screen.height };
  const base = {
    type: 'note',
    page: deviceWhere(device),
    viewport: { width: Math.round(screen.width), height: Math.round(screen.height) },
    ...(turnOf(turn) !== 0 && { turn: turnOf(turn) }),
    ...(up !== 0 && { screenTurn: up }),
    ...(shot !== undefined && { shot }),
  };
  if (kind === 'shot') return { ...base, kind: 'shot', rect: { x: 0, y: 0, w: screen.width, h: screen.height } };
  if (kind === 'area') return { ...base, kind: 'area', rect: pt, inside: axInside(tree, pt) };
  const hit = axAt(tree, pt.x, pt.y);
  const f = hit?.frame;
  const label = hit ? axText(hit) : '';
  return {
    ...base,
    kind: 'element',
    rect: f ? { x: f.x, y: f.y, w: f.width, h: f.height } : { x: pt.x, y: pt.y, w: 0, h: 0 },
    ...(hit && { tag: hit.type || hit.role_description || 'element' }),
    ...(label && { text: label }),
    ...(hit?.AXUniqueId && { selector: hit.AXUniqueId }),
  };
}

/** A note as the stage keeps it, with its state now: enough to draw it back on the device it was made on. */
export interface DeviceNoteSeen {
  readonly n: number;
  readonly state: PinState;
  readonly kind: PinKind;
  readonly rect: Rect;
  /** where it was made (`deviceWhere`) */
  readonly page: string;
  /** the screen in points as seen then */
  readonly viewport?: { readonly width: number; readonly height: number } | undefined;
  /** how the device was turned then (unset: upright) */
  readonly turn?: number | undefined;
  /** how far the screen as seen was turned from the accessibility tree the rect is in (unset: the same way) */
  readonly screenTurn?: number | undefined;
}

/** A turn as one of 0, 90, -90, 180 (270 is -90). */
const turnOf = (t: number): number => {
  const d = (((Math.round(t / 90) * 90) % 360) + 360) % 360;
  return d === 270 ? -90 : d;
};

/**
 * A box in fractions of a screen, as it is in the same screen turned `t` back (90: a screen seen turned a quarter
 * clockwise, to the list it was read from, upright): each corner moves, then the box is the two again.
 */
export function spin(f: Frac, t: number): Frac {
  const at = (x: number, y: number): [number, number] => {
    const q = turnOf(t);
    return q === 90 ? [y, 1 - x] : q === -90 ? [1 - y, x] : q === 180 ? [1 - x, 1 - y] : [x, y];
  };
  const [ax, ay] = at(f.x, f.y);
  const [bx, by] = at(f.x + f.w, f.y + f.h);
  return { x: Math.min(ax, bx), y: Math.min(ay, by), w: Math.abs(bx - ax), h: Math.abs(by - ay) };
}

/**
 * How far the screen as seen is turned from the accessibility tree read off it. Android turns itself, tree and all
 * (0). An iPhone screen that doesn't turn with the device (the home screen) keeps an upright tree: sideways the tree
 * is the other shape; upside down it's the same shape, and only iPads turn their screen that way.
 */
export function screenTurnOf(
  device: Pick<DeviceInfo, 'platform' | 'name'>,
  turn: number,
  tree: { width: number; height: number } | undefined,
  seen: { width: number; height: number },
): number {
  const t = turnOf(turn);
  if (device.platform !== 'ios' || t === 0 || !tree) return 0;
  if (t === 180) return /ipad/i.test(device.name) ? 0 : 180;
  return tree.width > tree.height !== seen.width > seen.height ? t : 0;
}

/**
 * The notes to draw over a device's screen: the ones made on `where` (this device) with it turned as it is now
 * (`turn`: a note made upright isn't drawn sideways or upside down, where it would point at the wrong place) and the
 * screen the same shape (`seen`, its size as seen now), each as fractions of the screen.
 */
export function deviceMarks(notes: readonly DeviceNoteSeen[], where: string, turn: number, seen: { width: number; height: number }): DeviceShownMark[] {
  const now = turnOf(turn);
  const wide = seen.width > seen.height;
  const out: DeviceShownMark[] = [];
  for (const p of notes) {
    const v = p.viewport;
    if (!v) continue;
    const up = turnOf(p.screenTurn ?? 0);
    // the tree's shape, as seen: a quarter turn swaps it
    const vWide = Math.abs(up) === 90 ? v.height > v.width : v.width > v.height;
    if (p.page !== where || v.width <= 0 || v.height <= 0 || turnOf(p.turn ?? 0) !== now || vWide !== wide) continue;
    const box = p.kind === 'element' || p.kind === 'area' ? p.kind : undefined;
    const f = spin({ x: p.rect.x / v.width, y: p.rect.y / v.height, w: p.rect.w / v.width, h: p.rect.h / v.height }, -up);
    out.push({ n: p.n, state: p.state, box, ...f });
  }
  return out;
}
