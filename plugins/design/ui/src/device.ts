// A note on a device (ADR-0188), DOM-free: a Pin, Area or Shot made on a simulator's screen becomes the same note
// message the page's script sends for a web app (model.ts pinOf reads both), with the device's accessibility element
// in place of the DOM's: its type, label and id. Places come in as fractions of the screen as seen; the note keeps
// them in points, like the accessibility tree.
import type { AxNode, DeviceInfo } from './commands.ts';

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
): Record<string, unknown> {
  const pt = { x: mark.x * screen.width, y: mark.y * screen.height, w: mark.w * screen.width, h: mark.h * screen.height };
  const base = {
    type: 'note',
    page: deviceWhere(device),
    viewport: { width: Math.round(screen.width), height: Math.round(screen.height) },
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
