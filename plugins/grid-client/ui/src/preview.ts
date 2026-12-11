// This wisp's own `grid-client.cloud` row (the preview block's address, the Home Screen tags). Where a box's page shows
// (ADR-0064) is box-preview.ts, loaded with the first task page rather than on the first screen (ADR-0011).
import { entityKey, type PluginClient } from '@wisp/client';
import { KIND, TOPIC, type CloudRow } from './commands.ts';

const watched = new WeakSet<PluginClient>();

/** This wisp's own `grid-client.cloud` row, its topic watched once per client (the preview block, the Home Screen tags). */
export function cloudRow(c: PluginClient): () => CloudRow | undefined {
  if (!watched.has(c)) {
    watched.add(c);
    c.watch(c.home, TOPIC, c.scope);
  }
  const row = c.entities.row<CloudRow>(KIND, entityKey(c.home, 'this'));
  return () => row() as CloudRow | undefined;
}
