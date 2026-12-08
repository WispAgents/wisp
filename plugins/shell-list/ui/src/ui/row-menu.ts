// The open row's menu, loaded after the first screen (ADR-0185): the list's own entries (model/menu.ts) laid out by
// the shell's taskMenu with what plugins attach to shell.row:menu. The list draws without it.

import type { MenuEntry } from '@wisp/ui';
import type { ResolvedExtension } from '@wisp/shell/contract';
import { menuEntryOf } from '@wisp/shell';
import { copyId, setUnread, toggleArchived, toggleDone, toggleForLater, togglePin } from '../actions.ts';
import { rowMenu, type RowOrderInfo } from '../model/menu.ts';
import { isOrderableSection, orderIdOf } from '../model/order-read.ts';
import { moveTaskStep, moveTaskToTop, resetTaskOrder } from '../order-actions.ts';
import type { SectionId } from '../model/sections.ts';
import { flatSession } from '../model/wire.ts';
import { KIND, type Session } from '../types.ts';
import type { ListEnv } from './env.ts';

/** Which orderable section holds `key` (and its entry's order id), or undefined in Done/Archived/Pinned/etc. */
export function orderPlacement(env: ListEnv, key: string): { readonly section: SectionId; readonly id: string; readonly info: RowOrderInfo } | undefined {
  if (!env.model) return undefined;
  const sec = env.model.sections();
  const order = env.model.taskOrder();
  for (const sid of ['needs', 'working', 'scheduled', 'forLater'] as const) {
    if (!isOrderableSection(sid)) continue;
    const entries = sec[sid];
    const idx = entries.findIndex((e) => (e.kind === 'task' && e.key === key) || (e.kind === 'group' && e.runs.some((r) => r.key === key)));
    if (idx < 0) continue;
    const entry = entries[idx];
    if (!entry) continue;
    const id = orderIdOf(entry);
    const ordered = order.includes(id);
    const canTop = idx > 0;
    const canUp = idx > 0;
    const canDown = idx < entries.length - 1;
    if (!canTop && !canUp && !canDown && !ordered) return undefined;
    return { section: sid, id, info: { canTop, canUp, canDown, ordered } };
  }
  return undefined;
}

/** The open row's menu: the list's actions, and what plugins attached to shell.row:menu. It reads the row tracked
 *  (built in a useDerived): after Save for later or Archive it says Unsave / Unarchive at once (QA round 1 #7). */
export function menuFor(env: ListEnv, plugins: readonly ResolvedExtension[]): MenuEntry[] {
  const key = env.menuFor();
  const s = key === undefined ? undefined : (env.client.entities.row<Session>(KIND.session, key)() as Session | undefined);
  if (!key || !s) return [];
  // as the list reads it: summary and body flat (branch, toShip, pr…), its key in `id`
  const session = (): { id: string; agent: string } => ({ ...flatSession(s), id: key });
  const shown = plugins.filter((x) => x.def.bar && (x.def.if?.({ client: env.client, config: x.config, session }) ?? true));
  const place = orderPlacement(env, key);
  return rowMenu({
    s,
    t: env.shell.t,
    plugins: shown.map((x) => menuEntryOf(x, { client: env.client, config: x.config, session }, env.shell.t, env.keys)),
    keys: env.keys,
    order: place?.info,
  });
}

/** A choice in the row menu. */
export function pick(env: ListEnv, value: string, plugins: readonly ResolvedExtension[]): void {
  const key = env.menuFor();
  const s = key === undefined ? undefined : (env.client.entities.peek<Session>(KIND.session, key) as Session | undefined);
  if (!key || !s) return;
  const a = env.actions;
  switch (value) {
    case 'open':
      return env.openTask(key);
    case 'rename':
      return env.askRename(key);
    case 'copy-id':
      return void copyId(a, key, (text) => env.shell.platform.copy(text));
    case 'later':
      return toggleForLater(a, key);
    case 'pin':
      return togglePin(a, key);
    case 'move-top':
    case 'move-up':
    case 'move-down':
    case 'reset-order': {
      const place = orderPlacement(env, key);
      if (!place) return;
      if (value === 'move-top') moveTaskToTop(env.client, place.id);
      else if (value === 'move-up') moveTaskStep(env.client, place.section, place.id, -1);
      else if (value === 'move-down') moveTaskStep(env.client, place.section, place.id, 1);
      else resetTaskOrder(env.client, place.id);
      return;
    }
    case 'read':
      return setUnread(a, key, !s.unread);
    case 'done':
      return toggleDone(a, key);
    case 'archive':
      return toggleArchived(a, key);
    case 'delete':
      return env.askDelete(key);
    default: {
      const x = plugins.find((p) => `x:${p.id}` === value);
      x?.def.bar?.select?.({ client: env.client, config: x.config, session: () => ({ ...flatSession(s), id: key }) });
    }
  }
}

