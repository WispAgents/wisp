// Hover-only reorder buttons and drag-to-reorder wiring for desktop feed rows (Needs you, Working,
// Scheduled, For later; Done and Archived ignore it). Loaded lazily after the first screen (ADR-0185),
// never loaded on phone apps.
import { Show, type JSX } from 'solid-js';
import { RowReorder, reorderable, type ReorderAttrs } from '@wisp/ui';
import { isOrderableSection, orderIdOf } from '../model/order-read.ts';
import { moveTaskStep, moveTaskToTop, reorderTask } from '../order-actions.ts';
import type { Entry, SectionId } from '../model/sections.ts';
import { useEnv, type ListEnv } from './env.ts';
import '../i18n/lazy.ts';

/** Per-section index cache keyed by the immutable entries array: O(1) per visible row instead of O(V×N) scans. */
const entryIndexes = new WeakMap<readonly Entry[], Map<string, number>>();
function indexOfOrderId(entries: readonly Entry[], orderId: string): number {
  let map = entryIndexes.get(entries);
  if (!map) {
    map = new Map();
    for (let i = 0; i < entries.length; i++) map.set(orderIdOf(entries[i]!), i);
    entryIndexes.set(entries, map);
  }
  return map.get(orderId) ?? -1;
}

/** Drag-to-reorder attrs for a row in Needs you, Working, Scheduled or For later (desktop only; Done ignores it). */
export function rowReorderAttrs(env: ListEnv, section: SectionId | undefined, orderId: string): ReorderAttrs | undefined {
  if (env.swipes || !section || !isOrderableSection(section)) return undefined;
  const entries = env.model.sections()[section];
  if (entries.length < 2) return undefined;
  return reorderable(
    `section:${section}`,
    orderId,
    () => env.model.sections()[section].map(orderIdOf),
    (moved, before) => reorderTask(env.client, section, moved, before),
  );
}

/** Hover-only Move to top / Move up / Move down buttons for an orderable section row (hidden at rest, hidden on phone). */
export function OrderButtons(props: { readonly section: SectionId | undefined; readonly orderId: string }): JSX.Element {
  const env = useEnv();
  const t = env.shell.t;
  const pos = (): { readonly sec: SectionId; readonly idx: number; readonly len: number } | undefined => {
    const sec = props.section;
    if (env.swipes || !sec || !isOrderableSection(sec)) return undefined;
    const entries = env.sections()[sec];
    if (entries.length < 2) return undefined;
    const idx = indexOfOrderId(entries, props.orderId);
    return idx < 0 ? undefined : { sec, idx, len: entries.length };
  };
  return (
    <Show when={pos()}>
      {(p) => (
        <RowReorder
          part="list.row.reorder"
          topLabel={t('shell-list.quick.top')}
          upLabel={t('shell-list.quick.up')}
          downLabel={t('shell-list.quick.down')}
          onTop={p().idx > 0 ? () => moveTaskToTop(env.client, props.orderId) : undefined}
          onUp={p().idx > 0 ? () => moveTaskStep(env.client, p().sec, props.orderId, -1) : undefined}
          onDown={p().idx < p().len - 1 ? () => moveTaskStep(env.client, p().sec, props.orderId, 1) : undefined}
        />
      )}
    </Show>
  );
}
