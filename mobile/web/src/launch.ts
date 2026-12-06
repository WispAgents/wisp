// Launching a computer (ADR-0065 step 8): the phone keeps every saved computer connected at once, each its own peer
// with its own tunnel or grid link and its own keys (the native side, round 226). Launching one makes it the shell's
// home, as v1's app opened that computer's wisp: new tasks start there, its settings and Machines are the ones shown,
// a bare task link is its. No peer is added, dropped or reconnected by a switch (only an unreachable one is asked to
// try now instead of after its backoff), so going back to another computer finds it as it was.
//
// A launched computer re-keyed by its first welcome, or forgotten, moves the home in followComputers (peers.ts), which
// adds and removes the peers; the launcher runs the shell again whenever the home changes.
//
// The launched computer is kept on the phone (`wisp.phone.launched`, a saved id: no token, nothing secret), so the
// next start runs the shell on it again, while the app still opens on Computers (ADR-0065 open question 3).
//
// Tasks waits for a computer (tasksReady): a tap on it says what to do until the shell's computer (the row marked
// Current) is online or on its way; then it opens that computer's tasks, as tapping its row would (R1-03: it read
// *Current · Online* and still refused). Launching one that isn't online yet keeps you on Computers with its row
// pending (Connecting) and Current where it was: it becomes Current, and its tasks open, the moment it connects, unless
// you went elsewhere meanwhile; a connect that fails leaves Current alone and the row says why (R1-09).
//
// The first wisp Cloud sign-in on a phone that never opened a computer opens the cloud computer (first): download,
// open, sign in, and you're in a working wisp.

import { computed, signal, subscribe, untracked, type Client, type PeerId, type Readable, type Scope } from '@wisp/client';
import { COMPUTERS_VIEW } from '@wisp/shell/pure';
import type { Computer } from './bridge.ts';
import type { StorageLike } from './migrate.ts';
import { peerMap, PHONE } from './peers.ts';
import { releaseHold } from './transport.ts';

export const LAUNCHED = 'wisp.phone.launched';

/** The home to start with: the computer launched last, else the first saved one, else the phone (no computer yet). */
export function startHome(list: readonly Computer[], storage: StorageLike | undefined): PeerId {
  const peers = peerMap(list);
  const last = storage?.getItem(LAUNCHED);
  return (last ? peers.get(last) : undefined) ?? peers.values().next().value ?? PHONE;
}

export interface Launcher {
  /** runs the shell on that computer and shows its tasks, at once when it's online, else once it connects (Current
   *  stays where it was meanwhile); false while its peer isn't there yet (a re-key landing). `switched` runs right
   *  before the switch, only if it happens (R2-04: Tasks and Crew narrowed to a computer that never connected) */
  launch(c: { readonly id: string; readonly peer: PeerId }, switched?: () => void): boolean;
  /** the computer you launched in this run (none before the first press) */
  readonly picked: Readable<PeerId | undefined>;
  /** the computer a launch waits on to connect: its row's pending state */
  readonly pending: Readable<PeerId | undefined>;
  /** after a wisp Cloud sign-in: launches `c` if this phone never opened a computer, once its peer is added; whether
   *  it will */
  first(c: { readonly id: string; readonly peer: PeerId }, switched?: () => void): boolean;
}

export interface LauncherOptions {
  client: Pick<Client, 'home' | 'setHome' | 'peers' | 'nav'>;
  storage?: StorageLike | undefined;
  /** the home changed (a launch, or followComputers re-keying or forgetting the launched computer): the app runs its
   *  shell again on the new one (what's mounted read the old home) */
  onSwitch?: (peer: PeerId) => void;
  /** owns the watch on the home */
  scope: Scope;
  /** a computer opened from here couldn't be reached (R3-07: the bar said "Opening …" and went back without a word) */
  failed?: (peer: PeerId) => void;
}

export function createLauncher(o: LauncherOptions): Launcher {
  o.scope.add(subscribe(o.client.home, (peer) => o.onSwitch?.(peer)));
  const picked = signal<PeerId | undefined>(undefined);
  const pending = signal<PeerId | undefined>(undefined);
  let waiting: (() => void) | undefined; // the launch still waiting for its computer to connect, or its peer to come
  const stopWaiting = (): void => {
    waiting?.();
    waiting = undefined;
  };
  o.scope.add(stopWaiting);
  const onComputers = (): boolean => {
    const main = untracked(o.client.nav.nav).main;
    return main.kind === 'view' && String(main.id) === COMPUTERS_VIEW;
  };
  const switchTo = (c: { readonly id: string; readonly peer: PeerId }, switched?: () => void): void => {
    // first (the Tasks list's computer filter): the shell run again on the switch reads it
    switched?.();
    o.storage?.setItem(LAUNCHED, c.id);
    picked(c.peer);
    o.client.setHome(c.peer); // the same one: nothing changes, nothing runs again
  };
  const launch = (c: { readonly id: string; readonly peer: PeerId }, switched?: () => void): boolean => {
    stopWaiting();
    if (!untracked(o.client.peers.list()).includes(c.peer)) return false;
    const status = o.client.peers.status(c.peer);
    const now = untracked(status).kind;
    // online (or too old to sync, which only its own shell explains): it's Current now, its tasks in the press's frame
    if (now === 'online' || now === 'incompatible') {
      switchTo(c, switched);
      if (now === 'online') o.client.nav.navigate({ t: 'home' });
      return true;
    }
    // not connected: its row pends, Current stays on the computer that works until this one does
    if (now === 'unreachable') {
      releaseHold(c.id); // you asked for it: a computer held after failing (R2-08) is tried now
      o.client.peers.reconnect(c.peer);
    }
    if (now === 'asleep') o.client.peers.wake(c.peer).catch(() => {}); // its row says why if it doesn't wake
    pending(c.peer);
    // an unreachable one asked again is connecting by now; if it still reads its old failure, that isn't this attempt's
    let tried = untracked(status).kind !== 'unreachable';
    let done = false;
    const stop = subscribe(status, (s) => {
      if (done) return;
      if (s.kind === 'online') {
        done = true;
        queueMicrotask(stopWaiting);
        switchTo(c, switched);
        if (onComputers()) o.client.nav.navigate({ t: 'home' });
      } else if (s.kind === 'connecting' || s.kind === 'waking') tried = true;
      else if (tried) {
        done = true; // it failed (its row says why) or fell asleep: nothing switches
        queueMicrotask(stopWaiting);
        if (s.kind === 'unreachable') o.failed?.(c.peer);
      }
    });
    waiting = () => {
      stop();
      if (untracked(pending) === c.peer) pending(undefined);
    };
    return true;
  };
  return {
    picked,
    pending,
    launch,
    first(c, switched) {
      if (o.storage?.getItem(LAUNCHED) || untracked(picked) !== undefined) return false; // you opened one before: yours stays
      if (launch(c, switched)) return true;
      // just saved: its peer is added once the native side's list says so (followComputers)
      stopWaiting();
      let done = false;
      const stop = subscribe(o.client.peers.list(), (peers) => {
        if (done || !peers.includes(c.peer)) return;
        done = true;
        // out of the list's own update; unless another launch came first (it stopped this one)
        queueMicrotask(() => void (waiting === stopAdded && launch(c, switched)));
      });
      const stopAdded = (): void => stop();
      waiting = stopAdded;
      return true;
    },
  };
}

export interface TasksReadyOptions {
  client: Pick<Client, 'home' | 'peers'>;
}

/** Whether the shell's Tasks can open: the shell's computer (the row marked Current) is online or connecting. The
 *  phone (no computer yet) never is. One per shell: the home is read once. */
export function tasksReady(o: TasksReadyOptions): Readable<boolean> {
  const home = untracked(o.client.home);
  if (home === PHONE) return computed(() => false);
  const status = o.client.peers.status(home);
  return computed(() => {
    const k = status().kind;
    return k === 'online' || k === 'connecting' || k === 'waking';
  });
}
