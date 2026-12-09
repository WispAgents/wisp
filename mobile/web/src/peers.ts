// Saved computers as peers. A phone has no wisp of its own, so every computer is a remote peer, all
// connected at once and merged in one store (plan §7.3.1).
//
// Peer ids: the computer's real peer id once known (the welcome says it; it is saved on the computer
// so the next start uses it), else `<kind>-<saved id>`, which is stable because the saved id never
// changes. The first welcome re-keys a computer from the derived id to the real one, once; after
// that the same wisp has the same id on every device. Two saved entries for one wisp (over SSH and
// through the grid) keep the derived id for the second, so neither replaces the other.

import { effect, peerId, untracked, type Client, type FetchLike, type PeerConfig, type PeerId, type Scope } from '@wisp/client';
import type { Computer, NativeBridge } from './bridge.ts';
import { bridgeTransport, releaseHold } from './transport.ts';

// @wisp/client's own rule for a peer id (ids.ts isPeerId, not exported)
const isPeerId = (s: string): boolean => /^[A-Za-z0-9._-]+$/.test(s);

/** The client's `home`: no wisp runs on a phone, so this peer is never added. Device settings only. */
export const PHONE: PeerId = peerId('phone');

export interface PhonePeersOptions {
  fetch?: FetchLike;
}

/** The id a computer's rows and commands go under. */
export function peerOf(c: Computer): PeerId {
  if (c.peer && isPeerId(c.peer) && c.peer !== PHONE) return peerId(c.peer);
  return peerId(`${c.kind}-${c.id.replace(/[^A-Za-z0-9._-]/g, '-')}`);
}

export function peerConfig(bridge: NativeBridge, c: Computer, o: PhonePeersOptions = {}): PeerConfig {
  return { peer: peerOf(c), name: c.name, transport: bridgeTransport(bridge, c, o.fetch ? { fetch: o.fetch } : {}) };
}

/** One peer per saved computer; for `client.start`, which restores each one's saved cursor. */
export async function phonePeers(bridge: NativeBridge, computers?: readonly Computer[], o: PhonePeersOptions = {}): Promise<PeerConfig[]> {
  const list = computers ?? (await bridge.list());
  const seen = new Set<PeerId>();
  const out: PeerConfig[] = [];
  for (const c of list) {
    const cfg = peerConfig(bridge, distinct(c, seen), o);
    seen.add(cfg.peer);
    out.push(cfg);
  }
  return out;
}

/** Each saved computer's peer id, as phonePeers and followComputers give them (a second entry for one wisp keeps its own). */
export function peerMap(list: readonly Computer[]): Map<string, PeerId> {
  const seen = new Set<PeerId>();
  const out = new Map<string, PeerId>();
  for (const c of list) {
    const peer = peerOf(distinct(c, seen));
    seen.add(peer);
    out.set(c.id, peer);
  }
  return out;
}

// A second entry claiming a peer id already used falls back to its own derived id.
function distinct(c: Computer, taken: ReadonlySet<PeerId>): Computer {
  if (!taken.has(peerOf(c))) return c;
  const { peer: _peer, ...rest } = c;
  return rest as Computer;
}

type Client_ = Pick<Client, 'addPeer' | 'removePeer' | 'peers'> & Partial<Pick<Client, 'home' | 'setHome'>>;

/**
 * Keeps the client's peers in step with the saved computers: added, forgotten, re-keyed when a
 * welcome names the real peer id. Owned by `scope`. A tunnel that comes back up skips the backoff.
 * The client's home (the launched computer, launch.ts) follows its computer: re-keyed with it, once
 * the new peer is added; forgotten, it moves to the first computer left (the phone with none).
 */
export function followComputers(client: Client_, bridge: NativeBridge, scope: Scope, known: readonly Computer[], o: PhonePeersOptions = {}): void {
  const current = new Map<string, { peer: PeerId; computer: Computer }>(); // by saved id
  let seen = new Set<PeerId>();
  for (const c of known) {
    const d = distinct(c, seen);
    seen.add(peerOf(d));
    current.set(c.id, { peer: peerOf(d), computer: d });
  }

  const apply = (list: readonly Computer[]): void => {
    const home = client.home ? untracked(client.home) : undefined;
    const homeId = [...current].find(([, e]) => e.peer === home)?.[0];
    const next = new Set(list.map((c) => c.id));
    for (const [id, e] of current) {
      if (next.has(id)) continue;
      current.delete(id);
      client.removePeer(e.peer);
    }
    seen = new Set([...current.values()].map((e) => e.peer));
    for (const raw of list) {
      const had = current.get(raw.id);
      if (had) seen.delete(had.peer);
      const c = distinct(raw, seen);
      const peer = peerOf(c);
      seen.add(peer);
      if (had?.peer === peer) {
        // renamed on this phone: the same peer and link, its new name (Computers' Rename)
        if (had.computer.name !== c.name) client.peers.rename?.(peer, c.name);
        current.set(raw.id, { peer, computer: c });
        continue;
      }
      if (had) client.removePeer(had.peer);
      client.addPeer(peerConfig(bridge, c, o));
      current.set(raw.id, { peer, computer: c });
    }
    if (!client.setHome || (homeId === undefined && home !== PHONE)) return;
    // the launched computer under its new id, else the first one left; the phone's home moves to the first one added
    const now = (homeId !== undefined ? current.get(homeId)?.peer : undefined) ?? current.values().next().value?.peer ?? PHONE;
    if (now !== home) client.setHome(now);
  };

  let reloads = 0; // only the newest list applies when two reloads overlap
  const reload = (): void => {
    const mine = ++reloads;
    bridge.list().then(
      (list) => {
        if (scope.alive && mine === reloads) apply(list);
      },
      () => {}, // the bridge is gone with the page: nothing to follow
    );
  };
  scope.add(bridge.onComputers(reload));

  // The welcome names the wisp: keep it on the computer, which re-keys it through onComputers.
  scope.add(
    client.peers.onLive((peer) => {
      const entry = [...current.values()].find((e) => e.peer === peer);
      const real = client.peers.info(peer)()?.peer;
      if (!entry || !real || entry.computer.peer || real === peer || !isPeerId(real)) return;
      if ([...current.values()].some((e) => e.peer === real)) return; // that wisp is already here by another way
      bridge.save({ id: entry.computer.id, peer: real }).catch(() => {});
    }),
  );

  // Back up after a drop: connect now on the new tunnel port instead of waiting on backoff or a stale socket.
  scope.add(
    bridge.onTunnel((e) => {
      const entry = current.get(e.id);
      if (e.state !== 'ready' || !entry) return;
      releaseHold(e.id); // signed in with the password, or back on its own: the sync may reach it again
      const kind = client.peers.status(entry.peer)().kind;
      if (kind !== 'asleep' && kind !== 'waking') client.peers.reconnect(entry.peer);
    }),
  );
}

/** A kept machine (wisp.machines' `machines_peer`), keyed `<the computer that keeps it>:<its id>`. */
interface MachineRow {
  readonly id: unknown;
  readonly body?: { readonly peer?: string | null; readonly name?: string; readonly data?: Record<string, unknown> | null } | null;
}

type Sandboxes_ = Pick<Client, 'addPeer' | 'removePeer' | 'entities'>;

/**
 * The sandboxes the phone's computers keep, as peers of their own (ADR-0192): a `/sandbox` task started from the phone
 * runs on its sandbox's peer, which the phone never had ("This task isn't here"). Each is reached through the computer
 * that keeps it (its link and token, `/api/peer/<machine>`), as the desktop app's followMachines does on its own wisp.
 * Only sandboxes: a computer's other machines are computers the phone saves for itself. One that goes is let go.
 */
export function followSandboxes(client: Sandboxes_, bridge: NativeBridge, scope: Scope, known: readonly Computer[], o: PhonePeersOptions = {}): void {
  let computers = known;
  const added = new Map<string, { peer: PeerId; of: PeerId }>(); // by machine id: its peer, and the computer's
  // by key: a synced row's own id is the bare machine id, the key says which computer keeps it (`<computer>:<id>`)
  const keys = client.entities.keys('machines_peer');
  const apply = (): void => {
    const byPeer = new Map<PeerId, Computer>();
    const ids = peerMap(computers);
    for (const c of computers) {
      const p = ids.get(c.id);
      if (p) byPeer.set(p, c);
    }
    const now = new Map<string, { peer: PeerId; name: string; computer: Computer; of: PeerId }>();
    for (const k of keys()) {
      const r = client.entities.row<MachineRow>('machines_peer', k)();
      const key = String(k);
      const at = key.indexOf(':');
      const machine = key.slice(at + 1);
      const of = key.slice(0, at);
      const computer = at > 0 && isPeerId(of) ? byPeer.get(peerId(of)) : undefined;
      if (!r?.body?.peer || !r.body.data?.['sandbox'] || !computer || !isPeerId(machine)) continue;
      now.set(machine, { peer: peerId(machine), name: r.body.name ?? machine, computer, of: peerId(of) });
    }
    for (const [machine, had] of added) {
      const next = now.get(machine);
      if (next && next.of === had.of) continue;
      client.removePeer(had.peer);
      added.delete(machine);
    }
    for (const [machine, m] of now) {
      if (added.has(machine)) continue;
      const via = `/api/peer/${encodeURIComponent(machine)}`;
      client.addPeer({ peer: m.peer, name: m.name, transport: bridgeTransport(bridge, m.computer, { ...(o.fetch && { fetch: o.fetch }), via }) });
      added.set(machine, { peer: m.peer, of: m.of });
    }
  };
  scope.add(effect(apply));
  scope.add(
    bridge.onComputers(() => {
      bridge.list().then(
        (list) => {
          if (!scope.alive) return;
          computers = list;
          apply();
        },
        () => {},
      );
    }),
  );
  scope.add(() => {
    for (const had of added.values()) client.removePeer(had.peer);
    added.clear();
  });
}

/** The sandboxes `home` keeps (its `machines_peer` rows keyed `<home>:<machine>` with `data.sandbox`), by the peer id
 *  followSandboxes gives each (the machine id): the phone watches them with the home (the shell's `watchWithHome`). */
export function sandboxesOf(client: Pick<Client, 'entities'>, home: PeerId): Set<string> {
  const out = new Set<string>();
  const prefix = `${home}:`;
  for (const k of client.entities.keys('machines_peer')()) {
    if (!k.startsWith(prefix)) continue;
    const r = client.entities.row<MachineRow>('machines_peer', k)();
    if (r?.body?.peer && r.body.data?.['sandbox']) out.add(k.slice(prefix.length));
  }
  return out;
}
