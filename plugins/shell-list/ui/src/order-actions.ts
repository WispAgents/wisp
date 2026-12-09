// Lazy write helpers for `runtime.taskOrder`, shared by row-reorder, row-menu and later.ts (never on first screen).
import { defineCommand, entityKey, type PeerId, type PluginClient } from '@wisp/client';
import { TASK_ORDER } from '@wisp/shell/pure';
import { isOrderableSection, moveStep, moveToTop, orderIdOf, reorderInSection, resetOrder } from './model/order.ts';
import type { SectionId } from './model/sections.ts';
import { peekModel } from './model-ref.ts';
import type { ListModel } from './state.ts';

const setTaskOrder = defineCommand<{ peer: PeerId; value: string[] }>({
  id: 'settings.set',
  owner: (a) => a.peer,
  wire: (a) => ({ key: TASK_ORDER, value: a.value }),
  optimistic: (_b, a) => [{ e: 'setting', id: entityKey(a.peer, TASK_ORDER), op: 'upsert', v: { key: TASK_ORDER, value: a.value, locked_by: null } as never }],
});

function liveOrderIds(model: ListModel): ReadonlySet<string> {
  const all = model.everything();
  const out = new Set<string>();
  for (const sec of ['needs', 'working', 'scheduled', 'forLater'] as const) for (const e of all[sec]) out.add(orderIdOf(e));
  return out;
}

function save(client: PluginClient, value: string[]): void {
  const peer = (client.homeNow ?? ((): PeerId => client.home))();
  void client.run(setTaskOrder, { peer, value }).catch(() => undefined);
}

export function reorderTask(client: PluginClient, section: SectionId, id: string, before: string | undefined): void {
  if (!isOrderableSection(section)) return;
  const model = peekModel(client);
  if (!model) return;
  const ids = model.sections()[section].map(orderIdOf);
  save(client, reorderInSection(model.taskOrder(), ids, id, before, liveOrderIds(model)));
}

export function moveTaskToTop(client: PluginClient, id: string): void {
  const model = peekModel(client);
  if (!model) return;
  save(client, moveToTop(model.taskOrder(), id, liveOrderIds(model)));
}

export function moveTaskStep(client: PluginClient, section: SectionId, id: string, delta: -1 | 1): void {
  if (!isOrderableSection(section)) return;
  const model = peekModel(client);
  if (!model) return;
  const ids = model.sections()[section].map(orderIdOf);
  save(client, moveStep(model.taskOrder(), ids, id, delta, liveOrderIds(model)));
}

export function resetTaskOrder(client: PluginClient, id: string): void {
  const model = peekModel(client);
  if (!model) return;
  save(client, resetOrder(model.taskOrder(), id, liveOrderIds(model)));
}
