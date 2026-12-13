// A task's requests without a client (tests read these): where a task is, and the band's order.

import type { Request } from './types.ts';

/** The task's peer and bare id from what the shell hands an extension (a key `peer:id`, or a bare id: this wisp's). */
export function splitTask(home: string, id: string): { peer: string; task: string } {
  const i = id.indexOf(':');
  return i < 0 ? { peer: home, task: id } : { peer: id.slice(0, i), task: id.slice(i + 1) };
}

/** Waiting first (oldest first, the order the agent asked), then the answered, newest first. */
export function ordered(rs: readonly Request[]): Request[] {
  const waiting = rs.filter((r) => r.state === 'waiting').sort((a, b) => a.at - b.at);
  const done = rs.filter((r) => r.state !== 'waiting').sort((a, b) => b.at - a.at);
  return [...waiting, ...done];
}

/** wisp's own keys in secrets.json (`kind: 'wisp'`), summed up for the *Kept by wisp* row: the connectors whose
 *  sign-in is kept (`connector:linear:oauth` → Linear, once however many keys it has), the machines' keys
 *  (`machines.3f2a`), and anything else. */
export function wispKeys(names: readonly string[]): { connectors: string[]; machines: number; other: number } {
  const connectors: string[] = [];
  let machines = 0;
  let other = 0;
  for (const n of names) {
    const c = /^connector:([^:]+):/.exec(n)?.[1];
    if (c) {
      const label = c.charAt(0).toUpperCase() + c.slice(1);
      if (!connectors.includes(label)) connectors.push(label);
    } else if (n.startsWith('machines.')) machines += 1;
    else other += 1;
  }
  return { connectors, machines, other };
}
