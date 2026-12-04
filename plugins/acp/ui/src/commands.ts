// wisp.acp's writes (plugins/acp/api commands): each shows at once, an edit on its row and the rest as its pressed
// control's pending state; a refusal rolls back and the shell toasts it.

import { defineCommand, entityKey, type EntityOps, type EntityReader, type PeerId } from '@wisp/client';
import { AGENT, type AgentRow, type EnvSet, type OnPeer, type RegistryView } from './types.ts';

function change(base: EntityReader, peer: PeerId, id: string, fn: (a: AgentRow) => AgentRow): EntityOps {
  const k = entityKey(peer, id);
  const cur = base.peek<AgentRow>(AGENT, k) as AgentRow | undefined;
  return cur ? [{ e: AGENT, id: k, op: 'upsert', v: fn(cur) }] : [];
}

/** ACP's registry, as this computer can run it (`fresh`: fetch it again, not the day's copy). */
export const registry = defineCommand<OnPeer & { fresh?: boolean }, RegistryView>({
  id: 'acp.registry',
  owner: (a) => a.peer,
  wire: (a) => (a.fresh ? { fresh: true } : {}),
  optimistic: 'none',
  pending: 'the registry list and its Refresh',
});

/** Add one from the registry (`registry`) or by its command line (`command`); its row comes on the topic. */
export const addAgent = defineCommand<OnPeer & { registry?: string; command?: string; name?: string; env?: EnvSet[] }, AgentRow>({
  id: 'acp.add',
  owner: (a) => a.peer,
  wire: ({ peer: _p, ...body }) => body,
  optimistic: 'none',
  pending: 'the pressed Add',
});

export const updateAgent = defineCommand<OnPeer & { id: string; name?: string; command?: string; env?: EnvSet[]; enabled?: boolean }>({
  id: 'acp.update',
  owner: (a) => entityKey(a.peer, a.id),
  wire: ({ peer: _p, ...body }) => body,
  optimistic: (base, a) =>
    change(base, a.peer, a.id, (r) => ({
      ...r,
      ...(a.name !== undefined && { name: a.name }),
      ...(a.command !== undefined && { line: a.command }),
      ...(a.enabled !== undefined && { enabled: a.enabled }),
      env: mergeEnv(r.env, a.env ?? []),
    })),
});

export const removeAgent = defineCommand<OnPeer & { id: string }>({
  id: 'acp.remove',
  owner: (a) => entityKey(a.peer, a.id),
  wire: (a) => ({ id: a.id }),
  optimistic: (base, a) => (base.peek(AGENT, entityKey(a.peer, a.id)) ? [{ e: AGENT, id: entityKey(a.peer, a.id), op: 'del' }] : []),
});

export const testAgent = defineCommand<OnPeer & { id: string }>({
  id: 'acp.test',
  owner: (a) => entityKey(a.peer, a.id),
  wire: (a) => ({ id: a.id }),
  optimistic: (base, a) => change(base, a.peer, a.id, (r) => ({ ...r, testing: true })),
});

/** Sign it in with one of its methods (ADR-0164): the row shows the sign-in at once (a key method: testing). */
export const signIn = defineCommand<OnPeer & { id: string; method: string; values?: EnvSet[] }, AgentRow>({
  id: 'acp.signIn',
  owner: (a) => entityKey(a.peer, a.id),
  wire: ({ peer: _p, ...body }) => body,
  optimistic: (base, a) =>
    change(base, a.peer, a.id, (r) => {
      const m = r.test?.methods?.find((x) => x.id === a.method);
      if (m?.kind === 'key') return { ...r, testing: true };
      return { ...r, signing: { method: a.method, at: Date.now(), input: m?.kind === 'terminal', live: true } };
    }),
});

/** A code typed back to its login under way. */
export const signInInput = defineCommand<OnPeer & { id: string; text: string }, AgentRow>({
  id: 'acp.signInInput',
  owner: (a) => entityKey(a.peer, a.id),
  wire: (a) => ({ id: a.id, text: a.text }),
  optimistic: 'none',
  pending: 'the sign-in box\'s Continue',
});

export const signInCancel = defineCommand<OnPeer & { id: string }, AgentRow>({
  id: 'acp.signInCancel',
  owner: (a) => entityKey(a.peer, a.id),
  wire: (a) => ({ id: a.id }),
  optimistic: (base, a) =>
    change(base, a.peer, a.id, (r) => {
      const { signing: _s, ...rest } = r;
      return rest;
    }),
});

/** The env as it reads after `sets`: a new key added, a value changed, an empty value removing it (a secret's empty
 *  value keeps it: nothing typed is no change). Never a secret's value on the row. */
export function mergeEnv(env: readonly { key: string; secret: boolean; value: string; set: boolean }[], sets: readonly EnvSet[]): AgentRow['env'] {
  const out = env.map((e) => ({ ...e }));
  for (const s of sets) {
    const at = out.findIndex((e) => e.key === s.key);
    const was = at >= 0 ? out[at] : undefined;
    if (s.value === '' && !(s.secret && was?.set)) {
      if (at >= 0) out.splice(at, 1);
      continue;
    }
    const next = { key: s.key, secret: s.secret, value: s.secret ? '' : s.value, set: s.value !== '' || (was?.set ?? false) };
    if (at >= 0) out[at] = next;
    else out.push(next);
  }
  return out;
}
