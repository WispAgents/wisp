// Hover-only drag grip (over the dot) + Move to top / Reset button (under the dot) and drag-to-reorder wiring for
// desktop feed rows (Needs you, Working, Scheduled, For later; Done and Archived ignore it). Loaded lazily after the
// first screen (ADR-0185), never loaded on phone apps.
import { Show, type JSX } from 'solid-js';
import { RowReorder, reorderable, useSignal, withDragOut, type ReorderAttrs } from '@wisp/ui';
import { canUndock, openTaskWindow } from '@wisp/shell';
import { isOrderableSection, orderIdOf } from '../model/order-read.ts';
import { moveTaskToTop, reorderTask, resetTaskOrder } from '../order-actions.ts';
import type { SectionId } from '../model/sections.ts';
import { useEnv, type ListEnv } from './env.ts';
import '../i18n/lazy.ts';

/** A row's drag (desktop only): reorder in Needs you, Working, Scheduled or For later (Done ignores it), and, given its
 *  task, out of the window in any section: the task opens in a window of its own (ADR-0211). A drop inside the window
 *  stays the list's: only a drag that ends past the window's edge, with nothing taking it, opens the window. */
export function rowReorderAttrs(env: ListEnv, section: SectionId | undefined, orderId: string, task?: string): ReorderAttrs | undefined {
  const order = orderAttrs(env, section, orderId);
  if (!task || env.swipes || !canUndock(env.shell)) return order;
  return withDragOut(order, () => void openTaskWindow(env.shell, task));
}

function orderAttrs(env: ListEnv, section: SectionId | undefined, orderId: string): ReorderAttrs | undefined {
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

/** Hover-only drag grip over the dot + Move to top (or Reset on a manually promoted top row) underneath. */
export function OrderButtons(props: { readonly section: SectionId | undefined; readonly orderId: string }): JSX.Element {
  const env = useEnv();
  const t = env.shell.t;
  const taskOrder = useSignal(env.model.taskOrder);
  const state = (): { readonly isFirst: boolean } | undefined => {
    const sec = props.section;
    if (env.swipes || !sec || !isOrderableSection(sec)) return undefined;
    const entries = env.sections()[sec];
    if (entries.length < 2 || entries[0] === undefined) return undefined;
    return { isFirst: orderIdOf(entries[0]) === props.orderId };
  };
  return (
    <Show when={state()}>
      {(s) => (
        <RowReorder
          part="list.row.reorder"
          grip
          gripLabel={t('shell-list.quick.drag')}
          topLabel={t('shell-list.quick.top')}
          resetLabel={t('shell-list.menu.reset-order')}
          onTop={!s().isFirst ? () => moveTaskToTop(env.client, props.orderId) : undefined}
          onReset={s().isFirst && taskOrder().includes(props.orderId) ? () => resetTaskOrder(env.client, props.orderId) : undefined}
        />
      )}
    </Show>
  );
}
