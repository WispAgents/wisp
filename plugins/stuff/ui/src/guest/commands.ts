// Live guest links' commands (wisp.share, ADR-0181). Each is routed by the task's key and sends its bare id. The link's
// state comes back with the task's next patch (its `wisp.share.guest` slot); the panel shows the answer meanwhile.
import { defineCommand, type EntityKey } from '@wisp/client';
import type { GuestOf, GuestShared } from './model.ts';

/** `<peer>:<id>` → `<id>`: the key routes the command, the peer reads its own id. */
const bare = (k: string): string => k.slice(k.indexOf(':') + 1);

/** The task's link (with its URL) and what's missing to make one. */
export const guestOf = defineCommand<{ session: EntityKey }, GuestOf>({
  id: 'share.guestOf',
  owner: (a) => a.session,
  wire: (a) => ({ session: bare(a.session) }),
  optimistic: 'none', pending: 'the guest panel’s placeholder',
});

/** A new link (ending the task's old one): the panel's Share live link / New link waits for it, busy in place. */
export const guestMake = defineCommand<{ session: EntityKey }, GuestShared>({
  id: 'share.guest',
  owner: (a) => a.session,
  wire: (a) => ({ session: bare(a.session) }),
  optimistic: 'none', pending: 'the stuff.guest.make control',
  dedupe: (a) => a.session,
});

/** Stop sharing: the panel drops the link at once and brings it back with the refusal. */
export const guestStop = defineCommand<{ session: EntityKey }>({
  id: 'share.guestStop',
  owner: (a) => a.session,
  wire: (a) => ({ session: bare(a.session) }),
  optimistic: 'none', pending: 'the stuff.guest.stop control',
});

/** Send a guest's Request as the owner's follow-up: its row leaves the dock at once (a local hide), back on a refusal. */
export const requestSend = defineCommand<{ session: EntityKey; id: string }>({
  id: 'share.requestSend',
  owner: (a) => a.session,
  wire: (a) => ({ session: bare(a.session), id: a.id }),
  optimistic: 'none', pending: 'the dock row, hidden at once',
  dedupe: (a) => a.id,
});

/** Dismiss it: the same, and nothing runs. */
export const requestDismiss = defineCommand<{ session: EntityKey; id: string }>({
  id: 'share.requestDismiss',
  owner: (a) => a.session,
  wire: (a) => ({ session: bare(a.session), id: a.id }),
  optimistic: 'none', pending: 'the dock row, hidden at once',
  dedupe: (a) => a.id,
});

export const GUEST_COMMANDS = [guestOf, guestMake, guestStop, requestSend, requestDismiss] as const;
