// Pure geometry the picker, the screenshots and the composer's frame share (tested in test/geometry.test.ts).

export type Rect = readonly [number, number, number, number];

/** A CSS-px box on the viewport → the capture's device-px crop, inside the image and at least 1×1. */
export function cropBox(r: Rect, dpr: number, imgW: number, imgH: number): [number, number, number, number] {
  const s = dpr > 0 ? dpr : 1;
  const x = Math.min(Math.max(0, Math.round(r[0] * s)), Math.max(0, imgW - 1));
  const y = Math.min(Math.max(0, Math.round(r[1] * s)), Math.max(0, imgH - 1));
  const w = Math.max(1, Math.min(Math.round(r[2] * s), imgW - x));
  const h = Math.max(1, Math.min(Math.round(r[3] * s), imgH - y));
  return [x, y, w, h];
}

/** The box around several (the composer sits beside all the picks). */
export function around(rs: readonly Rect[]): Rect | undefined {
  if (rs.length === 0) return undefined;
  let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const [x, y, w, h] of rs) {
    x0 = Math.min(x0, x);
    y0 = Math.min(y0, y);
    x1 = Math.max(x1, x + w);
    y1 = Math.max(y1, y + h);
  }
  return [x0, y0, x1 - x0, y1 - y0];
}

/** Two corners of a drag → its box. */
export function dragBox(ax: number, ay: number, bx: number, by: number): Rect {
  return [Math.min(ax, bx), Math.min(ay, by), Math.abs(bx - ax), Math.abs(by - ay)];
}

/** Where the composer goes (its top-left, viewport px): under the picks if it fits, else above, else over them at the
 *  bottom of the screen; always inside the viewport with a margin. No picks: the bottom centre. */
export function composerAt(near: Rect | undefined, w: number, h: number, vw: number, vh: number, gap = 12): [number, number] {
  const m = 12;
  const clampX = (x: number): number => Math.max(m, Math.min(x, vw - w - m));
  const clampY = (y: number): number => Math.max(m, Math.min(y, vh - h - m));
  if (!near) return [clampX((vw - w) / 2), clampY(vh - h - 48)];
  const [x, y, , rh] = near;
  const below = y + rh + gap;
  if (below + h <= vh - m) return [clampX(x), below];
  const above = y - gap - h;
  if (above >= m) return [clampX(x), above];
  return [clampX(x), clampY(vh - h - m)];
}

/** The composer's width in a window; its height with one row of picks. */
export const COMPOSER = { w: 560, h: 190 } as const;
export const composerWidth = (vw: number): number => Math.min(COMPOSER.w, vw - 24);

/** Whether the composer beside `near` stands over any of `rects`. */
export function coversAny(near: Rect, rects: readonly Rect[], vw: number, vh: number): boolean {
  const w = composerWidth(vw);
  const [x, y] = composerAt(near, w, COMPOSER.h, vw, vh);
  return rects.some((r) => r[0] < x + w && x < r[0] + r[2] && r[1] < y + COMPOSER.h && y < r[1] + r[3]);
}

/** A pick's thumbnail, 32 px tall: as wide as the pick is, up to 96 px; `cut` when there's more of it than shows. */
export function thumb(r: Rect | undefined): { readonly w: number; readonly cut: boolean } {
  if (!r || r[3] <= 0) return { w: 48, cut: false };
  const w = Math.round((r[2] / r[3]) * 32);
  return { w: Math.max(32, Math.min(w, 96)), cut: w > 96 };
}

/** A size like the inspector's: `362×220`. */
export const sizeLabel = (w: number, h: number): string => `${Math.round(w)}×${Math.round(h)}`;

/** Where a list opens: at what opened it, under the box or over it, whichever holds all of it. When neither does it takes the
 *  roomier one and scrolls, and only a window too low for that has it over the box. `by` is the left of what opened it; `top`
 *  and `bottom` are the box's. */
export function menuAt(by: number, top: number, bottom: number, w: number, h: number, vw: number, vh: number): { x: number; y: number; w: number; h: number } {
  const m = 12;
  const gap = 6;
  const least = 240;
  const wide = Math.min(w, vw - 2 * m);
  const x = Math.max(m, Math.min(by, vw - wide - m));
  const under = vh - m - bottom - gap;
  const over = top - gap - m;
  const room = Math.max(under, over);
  if (h > room && room < least) {
    const tall = Math.min(h, vh - 2 * m);
    return { x, y: Math.max(m, Math.min(bottom + gap, vh - m - tall)), w: wide, h: tall };
  }
  const tall = Math.min(h, room);
  return { x, y: tall <= under ? bottom + gap : top - gap - tall, w: wide, h: tall };
}
