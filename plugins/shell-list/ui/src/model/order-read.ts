// Tiny read-only helpers for `runtime.taskOrder` used on the first screen (sections.ts, state.ts).
// Write operations (moveToTop, reorderInSection, moveStep, resetOrder) live in order.ts and load lazily.
import type { Entry, SectionId } from './sections.ts';

/** Sections that honour manual order. Done and Archived (and Pinned/Shipping/Drafts) ignore it. */
export const ORDERABLE_SECTIONS: ReadonlySet<SectionId> = new Set(['needs', 'working', 'scheduled', 'forLater']);

export const isOrderableSection = (id: SectionId): boolean => ORDERABLE_SECTIONS.has(id);

/** Normalise the setting value into a deduplicated list of non-empty string ids. */
export function normalizeTaskOrder(raw: unknown): readonly string[] {
  if (!Array.isArray(raw)) return [];
  const out: string[] = [];
  for (const x of raw) if (typeof x === 'string' && x && !out.includes(x)) out.push(x);
  return out;
}

/** Stable cross-peer id stored in `runtime.taskOrder`: bare session id, `g:<groupId>`, or `p:<planId>`. */
export function orderIdOf(e: Entry): string {
  if (e.kind === 'task') return e.s.id;
  if (e.kind === 'plan') return `p:${e.plan.id}`;
  return e.key.endsWith(':a') ? e.key.slice(0, -2) : e.key;
}

/** Position lookup for sorting: lower index comes first; absent ids sort after ranked ones. */
export function rankMap(order: readonly string[]): ReadonlyMap<string, number> {
  const m = new Map<string, number>();
  for (let i = 0; i < order.length; i++) {
    const id = order[i];
    if (id !== undefined && !m.has(id)) m.set(id, i);
  }
  return m;
}
