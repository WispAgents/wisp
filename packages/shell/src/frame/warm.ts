// A task being typed in New task (v1 launcher.js warmLaunch, F-comp-43): its project's remote is fetched now
// (`worktrees.warm`), so Send doesn't wait on the network for the worktree's base. At most every 30 s a folder
// (a fetch is good for a minute); none in place, with No folder, or for another computer (it finds its own checkout).
// Typed a while (ADR-0198, ~1.5 s), it also asks for the project's worktree made ahead (`ahead`): the server makes one
// when `worktrees.makeAhead` is on, and Send takes it.
import { defineCommand } from '@wisp/client';

export const warm = defineCommand<{ peer: string; path: string; ahead?: boolean; mode?: string }, unknown>({
  id: 'worktrees.warm',
  owner: (a) => a.peer,
  wire: ({ path, ahead, mode }) => (ahead ? { path, ahead, ...(mode && { mode }) } : { path }),
  optimistic: 'none',
  pending: 'fetching the project',
});

export const WARM_EVERY_MS = 30_000;
/** How long a draft is typed before its worktree is made ahead (ADR-0198's A2: not on the first key). */
export const AHEAD_AFTER_MS = 1_500;
/** A pause this long starts a new stretch of typing (a draft left and come back to). */
export const TYPING_GAP_MS = 10_000;

/** The typing hook: called on each key with the folder to warm (undefined: nothing to warm). */
export function warmer(now: () => number, send: (path: string, ahead: boolean) => void): (path: string | undefined) => void {
  let last = { path: '', at: 0 };
  let ahead = { path: '', at: 0 };
  let typing = { path: '', since: 0, key: 0 };
  return (path) => {
    const t = now();
    if (!path) {
      typing = { path: '', since: 0, key: 0 };
      return;
    }
    if (path !== typing.path || t - typing.key > TYPING_GAP_MS) typing = { path, since: t, key: t };
    typing.key = t;
    if (!(path === last.path && t - last.at < WARM_EVERY_MS)) {
      last = { path, at: t };
      send(path, false);
    }
    if (t - typing.since >= AHEAD_AFTER_MS && !(path === ahead.path && t - ahead.at < WARM_EVERY_MS)) {
      ahead = { path, at: t };
      send(path, true);
    }
  };
}
