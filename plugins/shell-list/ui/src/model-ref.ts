// Tiny WeakMap bridge so lazy modules (later.ts, order-actions.ts) can reach the list's model
// without importing state.ts and splitting it out of TaskList's chunk (ADR-0185).
import type { PluginClient } from '@wisp/client';
import type { ListModel } from './state.ts';

const MODELS = new WeakMap<PluginClient, ListModel>();

export const registerModel = (client: PluginClient, m: ListModel): void => {
  MODELS.set(client, m);
};

export const peekModel = (client: PluginClient): ListModel | undefined => MODELS.get(client);
