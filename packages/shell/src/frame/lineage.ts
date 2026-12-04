// A subtask's lineage (v1 lineage.js): the tasks above it, its root first, so the task head can show them as crumbs
// (Lead › Subagent › title) and the user can walk back up the tree in one click. Pure: the caller reads the rows.
import { backOf } from './rows-view.ts';

/** One task above the open one: its entity key (to open it) and its title. */
export interface Ancestor {
  readonly key: string;
  readonly title: string;
}

/** As deep as the head goes: a delegate's delegate's delegate is already rare; a longer chain keeps its nearest. */
export const MAX_DEPTH = 8;

/**
 * The tasks above `key`, the root first. `read` gives a task's row by its key (undefined: not here, e.g. a lead on a
 * computer this one doesn't see); the walk stops there, at a loop, or at MAX_DEPTH (the nearest ancestors kept).
 */
export function lineageOf(
  key: string,
  read: (key: string) => { readonly parent_id?: string | null; readonly title: string } | undefined,
): readonly Ancestor[] {
  const up: Ancestor[] = [];
  const seen = new Set([key]);
  let at = backOf(key, read(key));
  while (at !== undefined && !seen.has(at) && up.length < MAX_DEPTH) {
    seen.add(at);
    const row = read(at);
    if (!row) break;
    up.push({ key: at, title: row.title });
    at = backOf(at, row);
  }
  return up.reverse();
}
