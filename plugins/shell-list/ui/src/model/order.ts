// Manual task order write operations (`runtime.taskOrder`): loaded lazily by row-reorder, row-menu and later.ts.
import { reordered } from '@wisp/ui/pure';
export { ORDERABLE_SECTIONS, isOrderableSection, normalizeTaskOrder, orderIdOf, rankMap } from './order-read.ts';

/** Bare id from an entity key (`local:01a…` → `01a…`), or the id itself if already bare. */
export const bareTaskId = (key: string): string => {
  const i = key.indexOf(':');
  return i >= 0 ? key.slice(i + 1) : key;
};

/** Prune stale ids (deleted/done/archived) when `live` is provided, keeping `keep` ids intact. */
function prune(order: readonly string[], live?: ReadonlySet<string>, keep?: ReadonlySet<string>): string[] {
  if (!live) return [...order];
  return order.filter((id) => live.has(id) || keep?.has(id) === true);
}

/** Put `id` first in `order` (so it leads whichever orderable section holds it). */
export function moveToTop(order: readonly string[], id: string, live?: ReadonlySet<string>): string[] {
  const base = prune(order, live).filter((x) => x !== id);
  return [id, ...base];
}

/** Remove `id` from `order` so it returns to automatic sorting in its section. */
export function resetOrder(order: readonly string[], id: string, live?: ReadonlySet<string>): string[] {
  return prune(order, live).filter((x) => x !== id);
}

/**
 * Reorder `movedId` before `beforeId` (or to the end when undefined) within one section whose current
 * displayed order is `sectionIds`. Only the shortest prefix needed to hold the new visual order is added
 * to `order`; entries from every other section stay untouched in their exact relative order.
 */
export function reorderInSection(
  order: readonly string[],
  sectionIds: readonly string[],
  movedId: string,
  beforeId: string | undefined,
  live?: ReadonlySet<string>,
): string[] {
  if (!sectionIds.includes(movedId)) return [...order];
  const next = reordered(sectionIds, movedId, beforeId);
  if (next.length === sectionIds.length && next.every((id, i) => id === sectionIds[i])) return [...order];

  const ranked = new Set(order);
  const pos = next.indexOf(movedId);
  let lastRanked = -1;
  for (let i = 0; i < next.length; i++) {
    const id = next[i];
    if (id !== undefined && ranked.has(id)) lastRanked = i;
  }
  const cut = Math.max(pos, lastRanked);
  const prefix = next.slice(0, cut + 1);

  const inSection = new Set(sectionIds);
  const keep = new Set(prefix);
  const cleaned = prune(order, live, keep);

  let insertAt = cleaned.findIndex((id) => inSection.has(id));
  if (insertAt < 0) insertAt = 0;
  const others = cleaned.filter((id) => !inSection.has(id));
  const at = Math.min(insertAt, others.length);
  return [...others.slice(0, at), ...prefix, ...others.slice(at)];
}

/** Move `id` up (`-1`) or down (`+1`) one position within `sectionIds`. */
export function moveStep(
  order: readonly string[],
  sectionIds: readonly string[],
  id: string,
  delta: -1 | 1,
  live?: ReadonlySet<string>,
): string[] {
  const i = sectionIds.indexOf(id);
  if (i < 0) return [...order];
  const j = i + delta;
  if (j < 0 || j >= sectionIds.length) return [...order];
  return reorderInSection(order, sectionIds, id, delta > 0 ? sectionIds[j + 1] : sectionIds[j], live);
}
