// The writes on a project, as resource ops on wisp.runtime's `project` kind: the Projects sheet and a project's
// right-click menu (Edit project…, Remove project; v1 #663) send the same ones. Each shows at once and rolls back with
// a toast if refused.
import { defineCommand, entityKey, homeSetting, type PeerId } from '@wisp/client';
import type { ShellContext } from '../contract.ts';
import { setSetting } from './commands.ts';
import { PROJECT_ORDER } from './rows-view.ts';

/** The colours a project can have (v1's c-<colour>), in the order the pickers show them. */
export const PROJECT_COLORS = ['violet', 'teal', 'amber', 'rose', 'sky', 'lime', 'orange', 'indigo', 'slate'] as const;

const row = (peer: string, name: string, spec: Record<string, unknown>) => ({ e: 'project', id: entityKey(peer as PeerId, name), op: 'upsert' as const, v: { id: name, body: spec } as never });

/** Add or change a project: its spec, as a resource. */
export const putProject = defineCommand<{ peer: string; name: string; spec: Record<string, unknown> }>({
  id: 'resources.apply',
  owner: (a) => a.peer,
  wire: (a) => ({ resources: [{ kind: 'project', name: a.name, spec: a.spec }], trust: true }),
  optimistic: (_b, a) => [row(a.peer, a.name, a.spec)],
});
/** Add a folder: named on the server (runtime.projectAdd, ADR-0077), so a taken name gets `-2` there, never an
 * overwrite; its row shows at once under the name it will most likely get (`guess`), replaced by the server's. */
export const addProject = defineCommand<{ peer: string; path: string; guess: string }, { name: string; path: string; created: boolean }>({
  id: 'runtime.projectAdd',
  owner: (a) => a.peer,
  wire: (a) => ({ path: a.path }),
  optimistic: (_b, a) => [row(a.peer, a.guess, { path: a.path })],
});
/** Remove a project from wisp: its tasks and its folder are kept. */
export const dropProject = defineCommand<{ peer: string; name: string }>({
  id: 'resources.apply',
  owner: (a) => a.peer,
  wire: (a) => ({ resources: [], destroy: [`project.${a.name}`] }),
  optimistic: (_b, a) => [{ e: 'project', id: entityKey(a.peer as PeerId, a.name), op: 'del' }],
});
/** A project's new name: the resource renamed, its tasks and order following. */
export const renameProject = defineCommand<{ peer: string; from: string; to: string; spec: Record<string, unknown> }>({
  id: 'resources.rename',
  owner: (a) => a.peer,
  wire: (a) => ({ kind: 'project', from: a.from, to: a.to }),
  optimistic: (_b, a) => [{ e: 'project', id: entityKey(a.peer as PeerId, a.from), op: 'del' }, row(a.peer, a.to, a.spec)],
});

/** A renamed project keeps the place you dragged it to: the order names projects, so the new name takes the old one's. */
export async function keepPlace(shell: ShellContext, peer: string, from: string, to: string): Promise<void> {
  const order = homeSetting<string[]>(shell.client, PROJECT_ORDER)();
  if (!Array.isArray(order) || !order.includes(from)) return;
  await shell.client.commands.run(setSetting, { peer, key: PROJECT_ORDER, value: order.map((x) => (x === from ? to : x)) }).catch(() => undefined);
}

/** A project row's spec as the store has it (its body), to write back with one field changed. */
export function specOf(rows: readonly unknown[], id: string): Record<string, unknown> {
  const r = rows.find((x) => (x as { id?: string }).id === id) as { body?: Record<string, unknown> } | undefined;
  return { ...(r?.body ?? {}) };
}
