// What Check in now does once the peer answers (CrewPhone, CrewPage): resolve the started task's
// entity key (local or on a machine/sandbox peer), open it, or say when the member is busy and the
// check-in was queued. Pure, DOM-free.
import { entityKey, ownerOf, type EntityKey, type PeerId } from '@wisp/client';
import type { CheckInResult } from './commands.ts';

/**
 * Entity key for a task started by `crew.checkin` / `crew.assign`.
 * Local tasks live under `<memberPeer>:<id>`. Remote/sandbox tasks arrive from the host as
 * `<machine>|<id>` and sync from that machine's peer as `<machine>:<id>`.
 */
export function startedTaskKey(
  memberKey: EntityKey,
  id: string,
  sessionKey: (id: string) => EntityKey | undefined,
  peers?: readonly PeerId[],
): EntityKey {
  const peer = ownerOf(memberKey);
  const bar = id.indexOf('|');
  if (bar > 0) {
    const machine = id.slice(0, bar);
    const bare = id.slice(bar + 1);
    const far = `${machine}:${bare}` as EntityKey;
    return sessionKey(far) ?? (peers?.includes(machine as PeerId) ? far : undefined) ?? sessionKey(id) ?? sessionKey(bare) ?? entityKey(peer, id);
  }
  const own = entityKey(peer, id);
  return sessionKey(own) ?? sessionKey(id) ?? own;
}

/** What to do after `crew.checkin` resolves: open the started task, or tell the user it queued. */
export type CheckInOutcome =
  | { readonly kind: 'open'; readonly key: EntityKey }
  | { readonly kind: 'queued' }
  | { readonly kind: 'none' };

export function checkInOutcome(
  memberKey: EntityKey,
  out: CheckInResult | undefined,
  sessionKey: (id: string) => EntityKey | undefined,
  peers?: readonly PeerId[],
): CheckInOutcome {
  const id = typeof out?.session?.id === 'string' && out.session.id ? out.session.id : undefined;
  if (id) return { kind: 'open', key: startedTaskKey(memberKey, id, sessionKey, peers) };
  if (out?.queued) return { kind: 'queued' };
  return { kind: 'none' };
}
