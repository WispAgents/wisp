// This Mac's writes (design/machine.md "Acting on it"), each a command to the peer the pane shows,
// with the patch the pane shows at once: a stopped row goes, a pause shows paused. A refusal rolls
// the patch back and the shell's toast says why. Ids follow the owning plugins' api crates:
// runtime.stop, later.add, worktrees.clean; machine.* and automations pause are wisp.machine's
// (asked of its Rust agent in the report).

import { defineCommand, entityKey, type CommandDef, type EntityKey, type EntityOps, type EntityReader, type PeerId } from '@wisp/client';
import type { PatchOp } from '@wisp/protocol';
import { LOAD, SNAPSHOT, THIS, type Freed, type MachineLoad, type MachineSnapshot } from './types.ts';

type ArrayKey = 'tasks' | 'crew' | 'leftovers' | 'reclaim';
interface Item {
  readonly id?: string;
  readonly pid?: number;
  readonly kind?: string;
  readonly ids?: readonly string[];
}

/** Removes the items `drop` picks from one of the snapshot's lists, last first so indexes hold. */
export function dropFrom(base: EntityReader, peer: PeerId, list: ArrayKey, drop: (x: Item) => boolean): EntityOps {
  const key = entityKey(peer, THIS);
  const m = base.peek<MachineSnapshot>(SNAPSHOT, key);
  if (!m) return [];
  const items = m[list] as readonly Item[];
  const ops: PatchOp[] = [];
  for (let i = items.length - 1; i >= 0; i--) {
    const x = items[i];
    if (x && drop(x)) ops.push({ op: 'remove', path: `/${list}/${i}` });
  }
  return ops.length ? [{ e: SNAPSHOT, id: key, op: 'patch', ops }] : [];
}

/** The pause on both readings, so the chip and the pane agree at once. */
function pauseOps(base: EntityReader, peer: PeerId, until: number): EntityOps {
  const key = entityKey(peer, THIS);
  const out: EntityOps[number][] = [];
  if (base.peek<MachineSnapshot>(SNAPSHOT, key)) out.push({ e: SNAPSHOT, id: key, op: 'patch', ops: [{ op: 'replace', path: '/guard/pausedUntil', value: until }] });
  if (base.peek<MachineLoad>(LOAD, key)) out.push({ e: LOAD, id: key, op: 'patch', ops: [{ op: 'replace', path: '/paused_until', value: until }] });
  return out;
}

const sameTask = (a: string, b: string, peer: PeerId): boolean => entityKey(peer, a) === entityKey(peer, b);

/** Stops one running task (its own Stop): the row goes from What's using it, and a crew row whose jobs all stopped. */
export const stopTask = defineCommand<{ id: EntityKey }>({
  id: 'runtime.stop',
  owner: (a) => a.id,
  optimistic: (base, a) => {
    const peer = a.id.slice(0, a.id.indexOf(':')) as PeerId;
    return dropFrom(base, peer, 'tasks', (x) => x.id !== undefined && sameTask(x.id, a.id, peer));
  },
});

/** Stops some of one task's processes (its Resources card): they go from its run's list and from Left behind at once. */
export function stopTaskPids(peer: PeerId): CommandDef<{ pids: readonly number[] }, { stopped: number; refused?: number }> {
  return defineCommand({
    id: 'machine.stop',
    owner: () => peer,
    optimistic: (base, a) => {
      const key = entityKey(peer, THIS);
      const m = base.peek<MachineSnapshot>(SNAPSHOT, key);
      if (!m) return [];
      const ops: PatchOp[] = [];
      m.tasks.forEach((tk, i) => {
        const list = tk.list ?? [];
        for (let j = list.length - 1; j >= 0; j--) if (a.pids.includes(list[j]?.pid ?? -1)) ops.push({ op: 'remove', path: `/tasks/${i}/list/${j}` });
      });
      for (let i = m.leftovers.length - 1; i >= 0; i--) if (a.pids.includes(m.leftovers[i]?.pid ?? -1)) ops.push({ op: 'remove', path: `/leftovers/${i}` });
      return ops.length ? [{ e: SNAPSHOT, id: key, op: 'patch', ops }] : [];
    },
  });
}

export interface MachineCommands {
  readonly stopPid: CommandDef<{ pid: number }>;
  /** Stop all: one call, so the rows go in one patch and the answer (with what it couldn't stop) is one toast */
  readonly stopPids: CommandDef<{ pids: readonly number[] }, { stopped: number; refused?: number }>;
  readonly pause: CommandDef<{ until: number }>;
  /** answers how many folders it queued (0: each in use again) */
  readonly clean: CommandDef<{ ids?: readonly string[]; leftovers?: readonly string[] }, { queued: number }>;
  /** build output only (ADR-0144): it runs in the background, a big `target/` for a minute, so each row shows
   * Removing… until it leaves the snapshot, which the peer samples again the moment the clean-up ends */
  readonly cleanBuild: CommandDef<{ ids: readonly string[]; leftovers?: readonly string[]; build: true }>;
  readonly harnessClean: CommandDef<{ ids?: readonly string[] }, { removed: number; freed: number }>;
  readonly fix: CommandDef<{ group: string }, { crew?: string; session?: string; queued?: boolean }>;
  readonly later: CommandDef<{ sessionId: string; text: string; at: number }>;
  /** a reading now: the page opening, or a removal sent (the peer samples every 10 s for the next 30 s, then once a
   * minute again; the kernel has no hook yet that tells it someone watches) */
  readonly read: CommandDef<Record<string, never>>;
}

/** The commands for one peer's machine: their owner is that peer, whatever the args. */
export function machineCommands(peer: PeerId): MachineCommands {
  return {
    stopPid: defineCommand({ id: 'machine.stop', owner: () => peer, optimistic: (base, a) => dropFrom(base, peer, 'leftovers', (x) => x.pid === a.pid) }),
    stopPids: defineCommand({
      id: 'machine.stop',
      owner: () => peer,
      optimistic: (base, a) => dropFrom(base, peer, 'leftovers', (x) => x.pid !== undefined && a.pids.includes(x.pid)),
    }),
    pause: defineCommand({ id: 'machine.automations.pause', owner: () => peer, optimistic: (base, a) => pauseOps(base, peer, a.until) }),
    // the group stays and turns into its folder list, ticked off as the clean-up goes (Space's FreeUp keeps it)
    clean: defineCommand({ id: 'worktrees.clean', owner: () => peer, optimistic: 'none', pending: 'the Free up space row, which lists its folders as they go' }),
    cleanBuild: defineCommand({ id: 'worktrees.clean', owner: () => peer, optimistic: 'none', pending: 'the build output row, which says Removing…' }),
    harnessClean: defineCommand({ id: 'machine.harness.clean', owner: () => peer, optimistic: 'none', pending: 'the machine.harness.clean control' }),
    fix: defineCommand({ id: 'machine.fix', owner: () => peer, optimistic: 'none', pending: 'the machine.fix control' }),
    read: defineCommand({ id: 'machine.read', owner: () => peer, optimistic: 'none', pending: 'the This computer pane, which shows its skeleton' }),
    later: defineCommand({ id: 'later.add', owner: (a) => entityKey(peer, a.sessionId), optimistic: 'none', pending: 'the later.add control' }),
  };
}

/** A pick group's Free (`machine.reclaim@1`): its own command, run on the pane's peer with the ticked ids. The rows stay
 * until the next measure says what went; the button's pending state is the feedback (ADR-0017). */
export function pickFree(peer: PeerId, id: string): CommandDef<{ ids: readonly string[] }, Freed> {
  return defineCommand({ id, owner: () => peer, optimistic: 'none', pending: 'the pick group\'s Free button' });
}
