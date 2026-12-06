// *Show tasks from* grouped as the Computers screen groups them (owner, 2026-12-03): each signed-in wisp Cloud
// account's computers under its name (its cloud computer first), then the ones this phone saved itself (Over SSH). v1's
// copies of an account's computers are in no group, so the sheet lists each computer once. Pure.

import type { PeerId } from '@wisp/client';
import type { ComputerGroup } from '@wisp/shell';
import type { Computer } from './bridge.ts';
import { accountComputers, shadowed, type CloudAccount } from './cloud.ts';

export function computerGroups(list: readonly Computer[], accounts: readonly CloudAccount[], peers: ReadonlyMap<string, PeerId>, t: (k: string) => string): ComputerGroup[] {
  const known = new Set(accounts.map((a) => a.key)); // a signed-out one too: the Computers screen keeps its card
  const peerOf = (c: Computer): string[] => {
    const p = peers.get(c.id);
    return p ? [p] : [];
  };
  const out: ComputerGroup[] = [];
  for (const a of accounts) {
    if (!known.has(a.key)) continue;
    const cs = accountComputers(a, list);
    const ps = cs.flatMap(peerOf);
    // a box (no computer of the person's behind it) is a cloud computer, as computerRows' `via` says it
    if (ps.length) out.push({ title: a.name || `@${a.handle}`, peers: ps, cloud: cs.filter((c) => c.kind === 'grid' && !c.computer).flatMap(peerOf) });
  }
  const twice = shadowed(list, known);
  const rest = list.filter((c) => !(c.kind === 'grid' && c.account && known.has(c.account)) && !twice.has(c.id));
  if (rest.length) out.push({ title: t(rest.every((c) => c.kind === 'ssh') ? 'phone.computers.ssh' : 'phone.computers.saved'), peers: rest.flatMap(peerOf) });
  return out;
}
