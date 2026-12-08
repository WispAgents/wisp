// Hover-only reorder buttons and drag-to-reorder wiring for desktop feed rows (Needs you, Working,
// Scheduled, For later; Done and Archived ignore it). Loaded lazily after the first screen (ADR-0185),
// never loaded on phone apps.
import { Show, type JSX } from 'solid-js';
import { RowReorder, reorderable, useSignal, type ReorderAttrs } from '@wisp/ui';
import { isOrderableSection, orderIdOf } from '../model/order-read.ts';
import { moveTaskStep, moveTaskToTop, reorderTask } from '../order-actions.ts';
import type { SectionId } from '../model/sections.ts';
import { useEnv, type ListEnv } from './env.ts';
import '../i18n/lazy.ts';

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
  const sections = useSignal(env.model.sections);
  const pos = (): { readonly sec: SectionId; readonly idx: number; readonly len: number } | undefined => {
    const sec = props.section;
    if (env.swipes || !sec || !isOrderableSection(sec)) return undefined;
    const entries = sections()[sec];
    if (entries.length < 2) return undefined;
    const idx = entries.findIndex((e) => orderIdOf(e) === props.orderId);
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
