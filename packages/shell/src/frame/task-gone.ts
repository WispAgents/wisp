// A task page whose task isn't in the store: still on its way (the skeleton), or not there at all (where to go, never
// a blank page). Not there: the key names no computer, the task's own topic answered without its row (a topic is a
// query: an unknown id lands empty), or nothing came within GONE_MS (a computer that never answers), as an opened
// turn gives up (turn-window.ts OPEN_TIMEOUT_MS).

import { createSignal, onCleanup, type Accessor } from 'solid-js';
import { ownerOf, type EntityKey, type PeerId } from '@wisp/client';
import type { Topic } from '@wisp/protocol';
import { useSignal } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { OPEN_TIMEOUT_MS } from './turn-window.ts';

/** How long a task page waits for its row before it says the task isn't here. */
export const GONE_MS = OPEN_TIMEOUT_MS;

export type TaskPageState = 'task' | 'loading' | 'gone';

/** What the page shows. Pure. */
export function taskPageState(o: { readonly key: string; readonly hasRow: boolean; readonly topicLoaded: boolean; readonly timedOut: boolean }): TaskPageState {
  if (o.hasRow) return 'task';
  const at = o.key.indexOf(':');
  if (at <= 0 || at === o.key.length - 1) return 'gone';
  return o.topicLoaded || o.timedOut ? 'gone' : 'loading';
}

/** The task's short id, as its chip shows it: the bare id's first 8. */
export const shortTaskId = (key: string): string => key.slice(key.indexOf(':') + 1).slice(0, 8);

/** The page's state for `key`, given its row: the wait starts as the page opens and ends with it. */
export function useTaskPageState(key: EntityKey, hasRow: Accessor<boolean>): Accessor<TaskPageState> {
  const shell = useShell();
  const bare = key.slice(key.indexOf(':') + 1);
  const named = key.indexOf(':') > 0;
  const loaded = named ? useSignal(shell.client.entities.loaded(ownerOf(key) as PeerId, `session:${bare}` as Topic)) : () => false;
  const [timedOut, setTimedOut] = createSignal(false);
  onCleanup(shell.client.scope.timeout(GONE_MS, () => setTimedOut(true)));
  return () => taskPageState({ key, hasRow: hasRow(), topicLoaded: loaded(), timedOut: timedOut() });
}
