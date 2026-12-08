// Hover-only reorder buttons and drag-to-reorder wiring for desktop feed rows (Needs you, Working,
// Scheduled, For later; Done and Archived ignore it). Loaded lazily after the first screen (ADR-0185),
// never loaded on phone apps.
import { Show, type JSX } from 'solid-js';
import { RowReorder, reorderable, type ReorderAttrs } from '@wisp/ui';
import { isOrderableSection, orderIdOf } from '../model/order-read.ts';
import { moveTaskToTop, reorderTask } from '../order-actions.ts';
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

/** Hover-only Move to top button tucked under the row's leading dot (hidden at rest, hidden on phone, omitted on row 0). */
export function OrderButtons(props: { readonly section: SectionId | undefined; readonly orderId: string }): JSX.Element {
  const env = useEnv();
  const t = env.shell.t;
  const canTop = (): boolean => {
    const sec = props.section;
    if (env.swipes || !sec || !isOrderableSection(sec)) return false;
    const entries = env.sections()[sec];
    return entries.length > 1 && entries[0] !== undefined && orderIdOf(entries[0]) !== props.orderId;
  };
  return (
    <Show when={canTop()}>
      <RowReorder part="list.row.reorder" topLabel={t('shell-list.quick.top')} onTop={() => moveTaskToTop(env.client, props.orderId)} />
    </Show>
  );
}
