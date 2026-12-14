// wisp.secrets' commands (plugins/secrets/api/src/lib.rs). Reads answer the pane and the picker; a request's rows come
// on the task's topic. Provide and the service-account token carry a value: `secret: true` keeps them out of the
// outbox's storage and out of any dedupe key (ADR-0190), and each press is its own run.

import { defineCommand, type PeerId } from '@wisp/client';
import type { Entry, Field, Item, ProviderStatus, Request, Status, Vault } from './types.ts';

type OnPeer = { readonly peer: PeerId };
const owner = (a: OnPeer): string => a.peer;

export const secretsStatus = defineCommand<OnPeer, Status>({ id: 'secrets.status', owner, wire: () => ({}), optimistic: 'none', pending: 'the provider card skeleton' });

export const secretsList = defineCommand<OnPeer, Entry[]>({ id: 'secrets.list', owner, wire: () => ({}), optimistic: 'none', pending: 'the Secrets list skeleton' });

type Where = OnPeer & { readonly provider?: string; readonly vault?: string; readonly item?: string };
const where = ({ peer: _p, ...a }: Where): unknown => a;

export const listVaults = defineCommand<Where, Vault[]>({ id: 'secrets.vaults', owner, wire: where, optimistic: 'none', pending: 'the vaults column skeleton' });
export const listItems = defineCommand<Where, Item[]>({ id: 'secrets.items', owner, wire: where, optimistic: 'none', pending: 'the items column skeleton' });
export const listFields = defineCommand<Where, Field[]>({ id: 'secrets.fields', owner, wire: where, optimistic: 'none', pending: 'the fields column skeleton' });

export const setRef = defineCommand<OnPeer & { readonly name: string; readonly reference: string }, Entry>({
  id: 'secrets.setRef',
  owner,
  wire: ({ peer: _p, ...a }) => a,
  optimistic: 'none',
  pending: 'the Add button',
});

export const setSecret = defineCommand<OnPeer & { readonly name: string; readonly value: string }, Entry>({
  id: 'secrets.set',
  owner,
  wire: ({ peer: _p, ...a }) => a,
  optimistic: 'none',
  pending: 'the Add button',
  secret: true,
});

export const removeSecret = defineCommand<OnPeer & { readonly name: string; readonly taskId?: string }, unknown>({
  id: 'secrets.remove',
  owner,
  wire: ({ peer: _p, ...a }) => a,
  optimistic: 'none',
  pending: 'the row menu',
});

export const setToken = defineCommand<OnPeer & { readonly provider: string; readonly token?: string }, ProviderStatus>({
  id: 'secrets.token',
  owner,
  wire: ({ peer: _p, ...a }) => a,
  optimistic: 'none',
  pending: 'the Save token / Disconnect button',
  secret: true,
});

export const provide = defineCommand<OnPeer & { readonly id: string; readonly value?: string; readonly reference?: string; readonly item?: string }, Request>({
  id: 'secrets.provide',
  owner,
  wire: ({ peer: _p, ...a }) => a,
  optimistic: 'none',
  pending: 'the Provide button',
  secret: true,
});

export const decline = defineCommand<OnPeer & { readonly id: string }, Request>({
  id: 'secrets.decline',
  owner,
  wire: ({ peer: _p, ...a }) => a,
  optimistic: 'none',
  pending: 'the Decline button',
});

export const ALL = [secretsStatus, secretsList, listVaults, listItems, listFields, setRef, setSecret, removeSecret, setToken, provide, decline];
