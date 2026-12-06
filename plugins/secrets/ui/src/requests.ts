// A task's secret requests, live: `secrets_request` rows on the task's own topic (`session:<id>`, which the open task
// already watches), newest last. Pure helpers are apart so tests read them without a client.

import type { EntityKey, PluginClient } from '@wisp/client';
import { useDerived } from '@wisp/ui';
import type { Accessor } from 'solid-js';
import { ordered } from './pure.ts';
import { KIND, requestOf, type Request, type RequestRow } from './types.ts';

export { ordered, splitTask } from './pure.ts';

export function useRequests(client: PluginClient, peer: () => string, task: () => string): Accessor<Request[]> {
  return useDerived(() => {
    const p = `${peer()}:`;
    const rows = client.entities
      .keys(KIND.request)()
      .filter((k: EntityKey) => k.startsWith(p))
      .map((k) => client.entities.row<RequestRow>(KIND.request, k)() as RequestRow | undefined)
      .filter((r): r is RequestRow => r !== undefined && r.task_id === task())
      .map(requestOf);
    return ordered(rows);
  });
}
