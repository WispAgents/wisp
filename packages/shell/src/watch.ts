// The topics every screen shares (plan §7.2.1): the list, settings, crew, machines and stuff, from
// every peer, while the app runs. Your own wisp's are live; another computer's are passive, so
// showing its rows never wakes a sleeping box (§7.2.3) — opening one of its tasks does, through the
// task's own `session:<id>` watch. A peer added later is watched from then on; a removed one stops.

import { effect, type Client, type PeerId, type Readable, type Scope } from '@wisp/client';
import type { Topic } from '@wisp/protocol';

export const CORE_TOPICS: readonly Topic[] = ['list', 'config', 'crew', 'machines', 'stuff'];

/** `onlyHome` (the phone app, ADR-0065): the home computer's alone; another computer's rows are never synced in the
 *  background (R1-05/R1-06: a phone synced a computer it never opened, 740 tasks, and showed its crew). */
export function watchCoreTopics(
  client: Client,
  home: PeerId | Readable<PeerId>,
  owner: Scope,
  onlyHome = false,
  allLists?: Readable<boolean>,
  withHome?: (home: PeerId) => ReadonlySet<string>,
): void {
  const homeOf = typeof home === 'function' ? home : (): PeerId => home;
  const per = new Map<PeerId, { scope: Scope; passive: boolean }>();
  const stop = effect(() => {
    const curHome = homeOf();
    // the phone's home, and what it says goes with it (the sandboxes it keeps: a `/sandbox` task runs on its own peer,
    // ADR-0192; the phone's sandboxesOf, kept out of the desktop's first screen)
    const kept = onlyHome ? withHome?.(curHome) : undefined;
    const peers = new Set(client.peers.list()().filter((p) => !onlyHome || p === curHome || kept?.has(p)));
    for (const [peer, entry] of per) {
      const wantPassive = peer !== curHome;
      if (peers.has(peer) && entry.passive === wantPassive) continue;
      entry.scope.dispose();
      per.delete(peer);
    }
    for (const peer of peers) {
      if (per.has(peer)) continue;
      const passive = peer !== curHome;
      const scope = owner.child(`watch:${peer}`);
      per.set(peer, { scope, passive });
      for (const topic of CORE_TOPICS) client.peers.watch(peer, topic, scope, { passive });
    }
  });
  owner.add(stop);
  if (onlyHome && allLists) watchOtherLists(client, homeOf, owner, allLists);
}

/** The phone's *All computers* (R2-05): while it's shown, each other online computer's task list is watched too
 *  (passive: never wakes a box), so its tasks join the list; left, they're let go at once (`release`), as a computer
 *  that stops being Current is. */
function watchOtherLists(client: Client, homeOf: () => PeerId, owner: Scope, on: Readable<boolean>): void {
  const lists = new Map<PeerId, Scope>();
  const stop = effect(() => {
    const curHome = homeOf();
    const want = new Set(on() ? client.peers.list()().filter((p) => p !== curHome && client.peers.status(p)().kind === 'online') : []);
    for (const [peer, scope] of lists) {
      if (want.has(peer)) continue;
      scope.dispose();
      lists.delete(peer);
      // not shown any more: out of memory now (a peer gone offline keeps them until it's back: it may come back)
      if (!on()) client.peers.release?.(peer);
    }
    for (const peer of want) {
      if (lists.has(peer)) continue;
      const scope = owner.child(`all-lists:${peer}`);
      lists.set(peer, scope);
      client.peers.watch(peer, 'list', scope, { passive: true });
    }
  });
  owner.add(stop);
}
