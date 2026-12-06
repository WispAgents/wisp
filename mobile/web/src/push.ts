// The iPhone's notifications with wisp closed (ADR-0180, ADR-0065 §3). The app's own key pair (WispSsh.pushToken: an
// X25519 key in the Keychain, shared with its Notification Service Extension) and its APNs device token come from the
// native side; the token goes to the grid's push relay once (POST /api/push/register with a signed-in wisp Cloud
// account's device token → an opaque handle), and each computer the phone reaches is paired with that handle and the
// public key (`push.pair`). From then on each wisp seals its finished / asks notes to this phone and the relay carries
// them to APNs: the extension opens them, so the note says what happened even with wisp closed.
//
// Nothing is asked here: the first task you start asks for notifications (watch.ts askNotifyOnce); until they are
// allowed (and the phone's switch is on) nothing registers. The switch turned off unpairs every computer it paired.
// An app without pushToken (Android today, which has no FCM yet) never starts any of it.
import { defineCommand, effect, signal, untracked, type Client, type FetchLike, type PeerId, type Readable, type WritableSignal } from '@wisp/client';
import type { Platform } from '@wisp/shell/platform';
import type { StorageLike } from './migrate.ts';

type KV = Pick<StorageLike, 'getItem' | 'setItem'>;

/** what this phone keeps: the relay it registered with, its handle there, the token and key it registered, and the
 *  device id each computer gave it when paired (`push.unpair`'s) */
export interface PushSaved {
  readonly grid: string;
  readonly handle: string;
  readonly apns: string;
  readonly publicKey: string;
  readonly paired: Readonly<Record<string, string>>;
}

export const PUSH_KEY = 'wisp.phone.push';

/** `push.pair`'s arguments (plugins/push/api PairArgs) */
export interface PairArgs {
  readonly handle: string;
  readonly publicKey: string;
  readonly platform: 'ios';
  readonly device: string;
  readonly relay: string;
}

/** Where this phone's push stands, for Settings → Notifications: 'on' (registered: notes reach it with wisp closed),
 *  'off' (not asked yet, the switch off, no wisp Cloud account to register with), 'failed' (registering or pairing
 *  went wrong: notes only while wisp is open), 'none' (an app without push). */
export type PushState = 'on' | 'off' | 'failed' | 'none';

export interface PhonePushDeps {
  /** WispSsh.pushToken: `{token, publicKey}` once notifications are allowed, `{state: 'prompt'|'denied'}` before; absent where the app has no push */
  readonly native?: () => Promise<unknown>;
  /** a signed-in wisp Cloud account: its grid and its device token (the relay takes only a phone's own sign-in) */
  readonly account: () => Promise<{ readonly grid: string; readonly token: string } | undefined>;
  readonly fetch: FetchLike;
  readonly storage: KV;
  readonly pair: (peer: PeerId, a: PairArgs) => Promise<unknown>;
  readonly unpair: (peer: PeerId, id: string) => Promise<unknown>;
  /** what the computers call this phone in `push.devices` */
  readonly device: string;
  /** where the state is written (app.tsx hands Settings a read of it through the platform) */
  readonly state?: WritableSignal<PushState>;
}

export interface PhonePush {
  readonly state: Readable<PushState>;
  /** notifications on (the switch on and allowed): registers if it must, then pairs each of `peers` not paired this run */
  readonly enable: (peers: readonly PeerId[]) => Promise<void>;
  /** the switch turned off: each of `peers` it paired forgets this phone */
  readonly disable: (peers: readonly PeerId[]) => Promise<void>;
}

const rec = (v: unknown): Record<string, unknown> => (v && typeof v === 'object' ? (v as Record<string, unknown>) : {});
const str = (v: unknown): string => (typeof v === 'string' ? v : '');

export function loadPush(storage: KV): PushSaved | undefined {
  try {
    const o = rec(JSON.parse(storage.getItem(PUSH_KEY) ?? 'null'));
    const paired = Object.fromEntries(Object.entries(rec(o['paired'])).filter((e): e is [string, string] => typeof e[1] === 'string'));
    const s = { grid: str(o['grid']), handle: str(o['handle']), apns: str(o['apns']), publicKey: str(o['publicKey']), paired };
    return s.grid && s.handle ? s : undefined;
  } catch {
    return undefined;
  }
}

/** POST /api/push/register on `grid`: the handle for `token`, keeping `handle` when the phone had one there. */
export async function registerApns(fetch: FetchLike, grid: string, auth: string, token: string, handle?: string): Promise<string> {
  const res = await fetch(`${grid}/api/push/register`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', accept: 'application/json', authorization: `Bearer ${auth}` },
    body: JSON.stringify({ platform: 'ios', token, ...(handle && { handle }) }),
    signal: new AbortController().signal,
  });
  let body: Record<string, unknown> = {};
  try {
    body = rec(JSON.parse(await res.text()));
  } catch {
    // no JSON: said by the status below
  }
  const got = str(body['handle']);
  if (!res.ok || !got) throw new Error(str(body['error']) || `the push relay answered ${res.status}`);
  return got;
}

export function phonePush(d: PhonePushDeps): PhonePush {
  const state = d.state ?? signal<PushState>('none');
  state(d.native ? 'off' : 'none');
  const done = new Set<PeerId>(); // paired this run: a computer that dropped the phone gets it again next launch
  let turn: Promise<void> = Promise.resolve(); // one at a time: a launch's lives and a resume never register twice
  const save = (s: PushSaved): void => d.storage.setItem(PUSH_KEY, JSON.stringify(s));
  const queued = (fn: () => Promise<void>): Promise<void> => (turn = turn.then(fn, fn).catch(() => undefined));

  const registered = async (): Promise<PushSaved | undefined> => {
    const r = rec(await d.native?.().catch(() => undefined));
    const token = str(r['token']);
    const publicKey = str(r['publicKey']);
    if (!token || !publicKey) return undefined; // not allowed yet (or denied): nothing registers, nothing is said
    const acct = await d.account();
    if (!acct) return undefined; // no wisp Cloud account: the relay takes only a phone's own sign-in
    const had = loadPush(d.storage);
    const same = had?.grid === acct.grid;
    if (same && had.apns === token && had.publicKey === publicKey) return had;
    const handle = await registerApns(d.fetch, acct.grid, acct.token, token, same ? had.handle : undefined);
    // a new handle or key: every computer pairs again (an old pairing seals to a key this phone no longer has)
    const keep = same && had.handle === handle && had.publicKey === publicKey;
    if (!keep) done.clear();
    const next = { grid: acct.grid, handle, apns: token, publicKey, paired: keep ? had.paired : {} };
    save(next);
    return next;
  };

  return {
    state,
    enable: (peers) =>
      queued(async () => {
        if (!d.native) return;
        let s: PushSaved | undefined;
        try {
          s = await registered();
        } catch {
          state('failed');
          return;
        }
        if (!s) return void state('off');
        let failed = false;
        for (const peer of peers) {
          if (done.has(peer)) continue;
          try {
            const r = rec(await d.pair(peer, { handle: s.handle, publicKey: s.publicKey, platform: 'ios', device: d.device, relay: s.grid }));
            done.add(peer);
            const id = str(r['id']);
            if (id) save((s = { ...s, paired: { ...s.paired, [peer]: id } }));
          } catch {
            failed = true; // an older wisp without wisp.push, or offline: it tells this phone nothing with wisp closed
          }
        }
        state(failed && Object.keys(s.paired).length === 0 ? 'failed' : 'on');
      }),
    disable: (peers) =>
      queued(async () => {
        const s = loadPush(d.storage);
        state(d.native ? 'off' : 'none');
        if (!s) return;
        const paired = { ...s.paired };
        for (const peer of peers) {
          const id = paired[peer];
          if (!id) continue;
          await d.unpair(peer, id).then(
            () => void delete paired[peer],
            () => undefined, // kept: unpaired the next time it's turned off
          );
          done.delete(peer);
        }
        save({ ...s, paired });
      }),
  };
}

type OnPeer = { readonly peer: PeerId };

export const pairPush = defineCommand<OnPeer & PairArgs, unknown>({
  id: 'push.pair',
  owner: (a) => a.peer,
  wire: ({ peer: _p, ...args }) => args,
  optimistic: 'none',
  pending: 'nothing on screen: the app pairs itself in the background',
  quiet: true, // an older wisp without wisp.push refuses it: notes still come while the app is open, no toast
});

export const unpairPush = defineCommand<OnPeer & { readonly id: string }, unknown>({
  id: 'push.unpair',
  owner: (a) => a.peer,
  wire: (a) => ({ id: a.id }),
  optimistic: 'none',
  pending: 'the Notifications switch, already off',
  quiet: true,
});

/** packages/shell's settings-decls.ts: the phone's notifications, on by default */
const PHONE_NOTIFY = 'shell.notify.phone';

/** Registers and pairs while the phone's switch is on: each computer as it comes live, again on the way back to the
 *  app (allowed in iOS Settings meanwhile, a refreshed token) and once notifications are first allowed (`kick`); the
 *  switch turned off unpairs them. → `kick`. */
export function followPush(client: Pick<Client, 'peers' | 'settings' | 'scope'>, platform: Pick<Platform, 'onResume'>, push: PhonePush): () => void {
  const on = client.settings.get(PHONE_NOTIFY);
  const isOn = (): boolean => untracked(on) !== false;
  const online = (): PeerId[] => untracked(client.peers.list()).filter((p) => untracked(client.peers.status(p)).kind === 'online');
  const kick = (): void => void (isOn() && push.enable(online()));
  client.scope.add(client.peers.onLive((peer) => void (isOn() && push.enable([peer]))));
  client.scope.add(platform.onResume(kick));
  let first = true;
  client.scope.add(
    effect(() => {
      const want = on() !== false;
      if (first) return void (first = false); // the first pass: the computers' onLive pair them
      void (want ? push.enable(online()) : push.disable(untracked(client.peers.list())));
    }),
  );
  return kick;
}
