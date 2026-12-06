// The follow-up queue (v1 queued.js, server/runner.js): pure list operations the reply box shows at
// once and declares as each command's optimistic patch, with the peer's own semantics so the patch
// and the answer agree. A Stop never discards anything: it only holds the queue (`queueHeld`).

import type { EntityKey, LocalOp } from '@wisp/client';
import { KIND, type QueueItem, type Row } from '../types.ts';
import '../i18n/lazy.ts';
import { taskSender } from './task-message.ts';

type Queue = readonly Row<QueueItem>[];

/** wisp's own items (reports back, repairs) can't be edited, combined or reordered by hand. */
// another task's message (ADR-0184) is that task's words: sent or cancelled, never edited or combined into the user's
export const editable = (q: Row<QueueItem>): boolean => q.id !== '' && q.by !== 'wisp' && taskSender(q.by) === undefined;

/** The row's tag: Next · after X finishes / Held after Stop / Queued #n, as an i18n key and vars. */
export function tagOf(index: number, held: boolean, name: string): { key: string; vars: Record<string, string | number> } {
  if (index > 0) return { key: 'shell-composer.queue.nth', vars: { n: index + 1 } };
  return held ? { key: 'shell-composer.queue.held', vars: {} } : { key: 'shell-composer.queue.next', vars: { name } };
}

/** The text changed; an empty or unchanged edit changes nothing (removing is ×, not editing). */
export function edit(queue: Queue, id: string, text: string): Queue {
  const t = text.trim();
  return queue.map((q) => (q.id === id && t && t !== q.text ? { ...q, text: t } : q));
}

export const remove = (queue: Queue, id: string): Queue => queue.filter((q) => q.id !== id);

/**
 * Several follow-ups as one: the texts trimmed and joined by a blank line, the files together, in the
 * first one's place with its mode and harness (server/runner.js mergeQueued).
 */
export function combine(queue: Queue, ids: readonly string[]): Queue {
  const picked = queue.filter((q) => ids.includes(q.id) && editable(q));
  const first = picked[0];
  if (!first || picked.length < 2) return queue;
  const merged: Row<QueueItem> = {
    ...first,
    text: picked.map((q) => q.text.trim()).join('\n\n'),
    attachments: picked.flatMap((q) => q.attachments ?? []),
  };
  return queue.flatMap((q) => (q.id === first.id ? [merged] : picked.includes(q) ? [] : [q]));
}

/** `ids` first in that order (unknown ones skipped), the rest after in their order (the peer's rule). */
export function reorder(queue: Queue, ids: readonly string[]): Queue {
  const byId = new Map(queue.map((q) => [q.id, q]));
  const first = ids.flatMap((id) => {
    const q = byId.get(id);
    return q ? [q] : [];
  });
  const seen = new Set(first.map((q) => q.id));
  return [...first, ...queue.filter((q) => !seen.has(q.id))];
}

/** The item at `from` moved to `to` (drag, Move up / Move down); the order as ids. */
export function moved(queue: Queue, from: number, to: number): string[] {
  const ids = queue.map((q) => q.id);
  if (from === to || from < 0 || from >= ids.length) return ids;
  const [id] = ids.splice(from, 1);
  ids.splice(Math.max(0, Math.min(ids.length, to)), 0, id ?? '');
  return ids;
}

/** Combine is offered when this row and the next can both be edited. */
export const canCombineNext = (queue: Queue, i: number): boolean => {
  const a = queue[i];
  const b = queue[i + 1];
  return !!a && !!b && editable(a) && editable(b);
};

/** The ids Combine all takes: every editable one, when there are more than two. */
export const combinableAll = (queue: Queue): string[] => {
  const ids = queue.filter(editable).map((q) => q.id);
  return ids.length > 2 ? ids : [];
};

/** v1 C:138: the confirm's quote, cut to 80 characters. */
export const quote = (text: string): string => (text.length > 80 ? `${text.slice(0, 80)}…` : text);

/** A queued follow-up as wisp.runtime syncs it: its own row on the task's topic (rows.rs queue_row), the item in `body`. */
export interface QueueItemRow {
  readonly id: string;
  readonly session_id?: string;
  readonly pos?: number;
  readonly body?: Row<QueueItem>;
}

/** A task row as the queue reads it: the store's (its `body`) or a flat one (the dev mock's, a test's). */
export interface QueueHolder {
  readonly queue?: Queue;
  readonly body?: { readonly queue?: Queue };
}

/** The task's queue: the one its row carries (the dev mock, a test's flat row), else its `queue_item` rows in `pos`
 * order (a real peer: the session row's body has no queue, rows.rs strips it). `session` is the bare task id. */
export function taskQueue(row: QueueHolder | undefined, items: readonly QueueItemRow[], session: string): Queue {
  const own = row?.body?.queue ?? row?.queue;
  if (own) return own;
  return items
    .filter((r) => r.session_id === session && r.body)
    .toSorted((a, b) => (a.pos ?? 0) - (b.pos ?? 0))
    .map((r) => ({ ...(r.body as Row<QueueItem>), id: r.body?.id ?? r.id }));
}

/** The ops that make the task's `queue_item` rows say `next` (a command's optimistic patch, as the peer's save_queue
 * writes them): a row for each item at its place, and the ones gone deleted. `task` is the task's entity key. */
export function queueRowOps(task: EntityKey, was: Queue, next: Queue): LocalOp[] {
  const i = task.indexOf(':');
  const peer = i < 0 ? '' : task.slice(0, i + 1);
  const session = task.slice(i + 1);
  const key = (id: string): EntityKey => `${peer}${id}` as EntityKey;
  const keep = new Set(next.map((q) => q.id));
  return [
    ...was.filter((q) => !keep.has(q.id)).map((q): LocalOp => ({ e: KIND.queueItem, id: key(q.id), op: 'del' })),
    ...next.map((q, pos): LocalOp => ({ e: KIND.queueItem, id: key(q.id), op: 'upsert', v: { id: q.id, session_id: session, pos, body: q } })),
  ];
}
