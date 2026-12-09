// A task's view (⌃., More → Ledger mode): Chat or Ledger for this task alone, over Settings → Chat → Ledger mode.
// Kept on the task itself (`ext["wisp.view"]`: 'chat' | 'ledger'; unset follows Settings), so every device shows the
// same and the agent answers to match: the runtime ends a Ledger task's turns with a report card and a Chat task's
// without (runtime host run.rs answer_style, finish.rs).
import { defineCommand, type EntityKey } from '@wisp/client';
import { SESSION } from '../rows.ts';
import type { ChatSettings } from './chat-settings.ts';

export type TaskView = 'chat' | 'ledger';

/** The task's ext slot the view is kept in (the runtime reads the same key). */
export const VIEW_SLOT = 'wisp.view';

/** The view a task's body keeps, or undefined when it follows Settings. */
export function viewOf(body: unknown): TaskView | undefined {
  const v = (body as { ext?: Record<string, unknown> } | undefined)?.ext?.[VIEW_SLOT];
  return v === 'chat' || v === 'ledger' ? v : undefined;
}

/** What the switch writes: the other view, or null (follow Settings) when the other view is what Settings says. */
export function nextView(chatNow: boolean, settingsChat: boolean): TaskView | null {
  const next: TaskView = chatNow ? 'ledger' : 'chat';
  return (next === 'chat') === settingsChat ? null : next;
}

/** The task's chat settings with its own view on top: Chat or Ledger; the rest as Settings says. */
export function withView(base: ChatSettings, view: () => TaskView | undefined): ChatSettings {
  return {
    ...base,
    chatMode: () => {
      const v = view();
      return v === undefined ? base.chatMode() : v === 'chat';
    },
  };
}

const bare = (id: string): string => id.slice(id.indexOf(':') + 1);

/** Switch one task between Chat and Ledger (`runtime.setExt` on `wisp.view`): the page changes at once. */
export const setView = defineCommand<{ id: string; view: TaskView | null }>({
  id: 'runtime.setExt',
  owner: (a) => a.id,
  wire: (a) => ({ id: bare(a.id), plugin: VIEW_SLOT, value: a.view }),
  optimistic: (base, a) => {
    const row = base.peek<{ body?: { ext?: Record<string, unknown> } }>(SESSION, a.id as EntityKey);
    if (!row?.body) return [];
    const { [VIEW_SLOT]: _was, ...rest } = row.body.ext ?? {};
    return [
      { e: SESSION, id: a.id as EntityKey, op: 'patch', ops: [{ op: 'add', path: '/body/ext', value: a.view ? { ...rest, [VIEW_SLOT]: a.view } : rest }] },
    ];
  },
});
