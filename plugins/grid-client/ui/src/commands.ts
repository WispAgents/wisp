// Settings → Cloud's writes: sign in (a device code the browser approves; another one adds an account), cancel
// it, switch account, sign out of one, and this computer on the grid or off. The row (`grid-client.cloud`, id
// `this`) shows each at once.
import { defineCommand, entityKey, type EntityOps, type EntityReader, type PeerId } from '@wisp/client';
import { removed, switched, type Account } from './accounts.ts';
import type { PhoneApp } from './phone.ts';

export const KIND = 'grid-client.cloud';
export const TOPIC = 'plugin:wisp.grid-client:cloud';
export const DEFAULT_GRID = 'grid.trywisp.dev';

export interface Computer {
  readonly on: boolean;
  /** off | connecting | online | retrying | gone */
  readonly state: string;
  readonly label: string;
  readonly url: string;
  readonly error: string;
}

export interface SignIn {
  readonly id: string;
  readonly grid: string;
  /** waiting | done | denied | expired | failed | cancelled */
  readonly state: string;
  readonly userCode: string;
  readonly verifyUrl: string;
  readonly error: string;
  readonly handle: string;
}

export interface CloudRow {
  readonly signedIn: boolean;
  readonly grid: string;
  readonly handle: string;
  readonly machine: string;
  readonly computer: Computer | null;
  readonly signin: SignIn | null;
  /** every account signed in to here, the current one marked (ADR-0061); missing on an older server */
  readonly accounts?: readonly Account[] | null;
  /** in a grid box, where its pages show (`https://p{port}--ada.grid.example`, ADR-0064); "" or missing elsewhere */
  readonly preview?: string;
  /** in a grid box, the grid's own address (its Home); "" or missing elsewhere (docs/ux/2026-11-18-grid.md #9) */
  readonly home?: string;
  /** the phone apps (ADR-0169): on the iPhone waitlist, Android's early access; missing on an older server */
  readonly phone?: PhoneApp | null;
}

const change = (base: EntityReader, peer: PeerId, fn: (r: CloudRow) => Partial<CloudRow>): EntityOps => {
  const id = entityKey(peer, 'this');
  const r = base.peek<CloudRow>(KIND, id);
  return r ? [{ e: KIND, id, op: 'upsert', v: { ...r, ...fn(r) } }] : [];
};

/** The grid's address as typed: `grid.trywisp.dev` means https; a local one (`wisp.localhost:4971`, `127.0.0.1`) plain
 *  http, as the server reads it (grid-client core `grid_url`). */
export const gridUrl = (typed: string): string => {
  const t = typed.trim() || DEFAULT_GRID;
  if (/^https?:\/\//.test(t)) return t;
  const local = /^(localhost|127\.0\.0\.1)(:|$)/.test(t) || /\.localhost(:|$|\/)/.test(t);
  return `${local ? 'http' : 'https'}://${t}`;
};

export const signIn = defineCommand<{ peer: PeerId; grid: string }, SignIn>({
  id: 'grid-client.signin',
  owner: (a) => a.peer,
  wire: (a) => ({ grid: gridUrl(a.grid) }),
  optimistic: 'none',
  pending: 'the Sign in button',
});

export const cancelSignIn = defineCommand<{ peer: PeerId; id: string }>({
  id: 'grid-client.signinCancel',
  owner: (a) => a.peer,
  wire: (a) => ({ id: a.id }),
  optimistic: (base, a) => change(base, a.peer, () => ({ signin: null })),
});

export const signOut = defineCommand<{ peer: PeerId }>({
  id: 'grid-client.signout',
  owner: (a) => a.peer,
  wire: () => ({}),
  optimistic: (base, a) => change(base, a.peer, (r) => removed(r, `${r.grid}#${r.handle}`)),
});

export const switchAccount = defineCommand<{ peer: PeerId; key: string }>({
  id: 'grid-client.accountSwitch',
  owner: (a) => a.peer,
  wire: (a) => ({ key: a.key }),
  optimistic: (base, a) => change(base, a.peer, (r) => switched(r, a.key)),
});

export const removeAccount = defineCommand<{ peer: PeerId; key: string }>({
  id: 'grid-client.accountRemove',
  owner: (a) => a.peer,
  wire: (a) => ({ key: a.key }),
  optimistic: (base, a) => change(base, a.peer, (r) => removed(r, a.key)),
});

/** Add to your phone (ADR-0161): a one-time code from the grid, as the QR the phone app scans to sign in as you. */
export interface PhonePair {
  readonly grid: string;
  readonly code: string;
  readonly expiresAt: number;
  readonly qr: readonly string[];
}
export const phonePair = defineCommand<{ peer: PeerId }, PhonePair>({ id: 'grid-client.phonePair', owner: (a) => a.peer, wire: () => ({}), optimistic: 'none', pending: 'the QR code skeleton' });

export const setComputer = defineCommand<{ peer: PeerId; on: boolean }>({
  id: 'grid-client.computer',
  owner: (a) => a.peer,
  wire: (a) => ({ on: a.on }),
  optimistic: (base, a) => change(base, a.peer, (r) => ({ computer: r.computer ? { ...r.computer, on: a.on, state: a.on ? 'connecting' : 'off' } : null })),
});

/** What's kept of the phone apps, and the signed-in account's address to offer (ADR-0169). */
export const phoneApp = defineCommand<{ peer: PeerId }, PhoneApp>({ id: 'grid-client.phoneApp', owner: (a) => a.peer, wire: () => ({}), optimistic: 'none', pending: 'the address line (a skeleton)' });

/** The iPhone waitlist, or Android's early access: the row's button shows Sending until wisp's grid answers. */
export const joinPhoneApp = defineCommand<{ peer: PeerId; email: string; platform: 'ios' | 'android' }, PhoneApp>({
  id: 'grid-client.phoneAppJoin',
  owner: (a) => a.peer,
  wire: (a) => ({ email: a.email.trim(), platform: a.platform }),
  optimistic: 'none',
  pending: 'the row’s button (Sending)',
});
