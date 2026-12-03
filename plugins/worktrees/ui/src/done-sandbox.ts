// Done asks about the task's sandbox too (design/worktrees-on-done.md § Sandboxes): wisp.sandbox says which of this
// client's own wisp's sandboxes the task leaves (its own `/sandbox`, its goal's judges') and whether deleting each loses
// work. They're rows of the same dialog, under the same setting: a sandbox row's path is `sandbox:<machine>`, never a
// folder's, so what goes to worktrees.done.apply and what goes to sandbox.drop split by it.

import type { DoneFolder, OnDone } from './types.ts';

/** One sandbox a task leaves (wisp.sandbox `TaskSandbox`). */
export interface TaskSandbox {
  readonly machine: string;
  readonly sandbox: string;
  readonly name: string;
  /** `task` (its own) or `judges` (its goal's) */
  readonly owner: string;
  readonly state: string;
  /** deleting it loses work; null: it couldn't be asked */
  readonly holds: boolean | null;
  readonly uncommitted?: number;
}

const PREFIX = 'sandbox:';

export const isSandbox = (f: DoneFolder): boolean => f.sandbox !== undefined;

/** A sandbox as a dialog row: `only` says what deleting it loses (null: couldn't ask, which counts as holding work). */
export function sandboxRow(s: TaskSandbox, task: string): DoneFolder {
  const uncommitted = s.uncommitted ?? null;
  return {
    path: `${PREFIX}${s.machine}`,
    task,
    title: s.name,
    own: s.owner !== 'judges',
    branch: s.name,
    size: 0,
    only: s.holds === null ? null : s.holds ? Math.max(1, uncommitted ?? 0) : 0,
    uncommitted,
    unpushed: 0,
    pr: null,
    kept: false,
    sandbox: { machine: s.machine, judges: s.owner === 'judges' },
  };
}

/** Of these paths, the folders (worktrees.done.apply's) and the sandboxes' machines (sandbox.drop's). */
export function split(paths: readonly string[], rows: readonly DoneFolder[]): { folders: string[]; machines: string[] } {
  const machines: string[] = [];
  const folders: string[] = [];
  for (const p of paths) {
    const sb = rows.find((f) => f.path === p)?.sandbox;
    if (sb) machines.push(sb.machine);
    else if (!p.startsWith(PREFIX)) folders.push(p);
  }
  return { folders, machines };
}

/** A setting's raw value as Done reads it (wisp-worktrees-core `on_done`): anything else asks. */
export const onDoneOf = (v: unknown): OnDone => (v === 'remove' || v === 'keep' ? v : 'ask');

/**
 * Whose `worktrees.onDone` answers, and where Always do this writes it. The task's own wisp, as before; but a task that
 * runs in a sandbox lives on the sandbox's wisp, whose settings aren't the user's, so when its sandbox is asked about
 * the setting is this client's own wisp's.
 */
export function settingPeer<P extends string>(taskPeer: P, home: P, sandboxes: number): P {
  return sandboxes > 0 && taskPeer !== home ? home : taskPeer;
}
