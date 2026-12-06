// The Computers screen's rows (ADR-0065 step 8, design/mobile.md §A.2 Computers), from the saved computers and each
// one's peer: its name, how it's reached, its state as a word (*Online*, *Connecting*, *Offline*, *Asleep*, never a
// disabled button), and which one is launched (the shell's home: new tasks, its settings). Pure.

import type { PeerId, PeerStatus } from '@wisp/client';
import { sshFailure, type Computer, type SshFailure } from './bridge.ts';

export type ComputerState = 'online' | 'connecting' | 'offline' | 'asleep' | 'update';

export interface ComputerRow {
  readonly id: string;
  readonly peer: PeerId;
  readonly name: string;
  /** how the phone reaches it: an i18n key's last part (`phone.via.<via>`) */
  readonly via: 'ssh' | 'cloud' | 'grid';
  readonly state: ComputerState;
  /** the launched computer: the shell runs on it */
  readonly current: boolean;
  /** its wisp has answered this phone at least once (a peer id learnt from a welcome): it runs there, with tasks */
  readonly met: boolean;
}

export function stateOf(s: PeerStatus | undefined): ComputerState {
  switch (s?.kind) {
    case 'online':
      return 'online';
    case 'connecting':
    case 'waking':
      return 'connecting';
    // not tried yet (just signed in, the app just opened): Connecting until a first try fails (IOS-29: both computers
    // read Offline for a moment right after sign-in)
    case 'unreachable':
      return UNTRIED.has(s.reason) ? 'connecting' : 'offline';
    case 'asleep':
      return 'asleep';
    case 'incompatible':
      return 'update';
    default:
      return 'offline';
  }
}

/** One row per saved computer, in the saved order. `peers` maps a saved id to its peer (peerMap). */
export function computerRows(list: readonly Computer[], peers: ReadonlyMap<string, PeerId>, status: (peer: PeerId) => PeerStatus | undefined, home: PeerId): ComputerRow[] {
  const out: ComputerRow[] = [];
  for (const c of list) {
    const peer = peers.get(c.id);
    if (!peer) continue;
    const via = c.kind === 'ssh' ? 'ssh' : c.computer ? 'grid' : 'cloud';
    out.push({ id: c.id, peer, name: c.name, via, state: stateOf(status(peer)), current: peer === home, met: c.peer !== undefined });
  }
  return out;
}

/** the client's words for a peer it hasn't tried yet (peers.ts: not added to the client, or added and not tried) */
const UNTRIED: ReadonlySet<string> = new Set(['not added', 'not connected']);

// the client's own words for a peer it hasn't tried yet or that just dropped: not a reason to show
const PLACEHOLDER = new Set(['not added', 'not connected', 'connection closed', 'aborted']);

/** Why an SSH computer's row is Offline, in plain words (R1-02: the reason was dropped): `password` asks for it once;
 *  none while it connects, for a changed key (its row has Trust the new key), or before any attempt. */
export function rowWhy(via: ComputerRow['via'], s: PeerStatus | undefined): { readonly kind: Exclude<SshFailure, 'keyChanged'>; readonly reason: string } | undefined {
  if (via !== 'ssh' || s?.kind !== 'unreachable' || PLACEHOLDER.has(s.reason)) return undefined;
  const kind = sshFailure(s.reason);
  return kind === 'keyChanged' ? undefined : { kind, reason: s.reason };
}
