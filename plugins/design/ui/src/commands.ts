// What Design mode asks other plugins for, through their commands only (ADR-0003): wisp.terminal runs the task's app
// and its preview (ADR-0049, ADR-0182), wisp.runtime takes the follow-up the notes go in.
import { defineCommand, type EntityKey } from '@wisp/client';
import { bare } from './row.ts';

/** What `terminal.run.info` says: whether the app runs, its PORT, the folder's guess, the preview's proxy. */
export interface RunInfo {
  readonly open: boolean;
  readonly port: number;
  readonly dir: string;
  readonly guess?: string;
  readonly proxy?: number;
}

export const runInfo = defineCommand<{ key: EntityKey }, RunInfo>({
  id: 'terminal.run.info',
  owner: (a) => a.key,
  wire: (a) => ({ id: bare(a.key) }),
  optimistic: 'none',
  pending: 'the Design stage (its skeleton)',
});

export const runStart = defineCommand<{ key: EntityKey; command: string; restart?: boolean }, { ok: boolean; started: boolean; port: number; proxy?: number }>({
  id: 'terminal.run.start',
  owner: (a) => a.key,
  wire: (a) => ({ id: bare(a.key), command: a.command, cols: 100, rows: 24, ...(a.restart && { restart: true }) }),
  optimistic: 'none',
  pending: 'the stage says Starting',
});

export const runInput = defineCommand<{ key: EntityKey; data: string }, { ok: boolean }>({
  id: 'terminal.input',
  owner: (a) => a.key,
  wire: (a) => ({ kind: 'run', id: bare(a.key), data: a.data }),
  optimistic: 'none',
  pending: 'none: keys go in as typed',
});

/** A server already running in the task's preview (`port` 0: back to the task's own app). */
export const previewAttach = defineCommand<{ key: EntityKey; port: number; path?: string; label?: string; stuff?: string }, { proxy?: number }>({
  id: 'terminal.preview.attach',
  owner: (a) => a.key,
  wire: (a) => ({ id: bare(a.key), port: a.port, path: a.path ?? '', label: a.label ?? '', stuff: a.stuff ?? '' }),
  optimistic: 'none',
  pending: 'the stage says Starting',
});

/** The notes as the task's follow-up (Send notes): the task shows it's starting at once. */
export const followUp = defineCommand<{ id: EntityKey; text: string; turnId: EntityKey; idx: number; at: number; attachments?: readonly { id: string; name: string; mime: string; size: number }[] }>({
  id: 'runtime.followUp',
  owner: (a) => a.id,
  wire: (a) => ({ ...a, id: bare(a.id), turnId: bare(a.turnId) }),
  optimistic: (_base, a) => [
    {
      e: 'session',
      id: a.id,
      op: 'patch',
      ops: [
        { op: 'replace', path: '/state', value: 'running' },
        { op: 'replace', path: '/summary/live', value: 'Starting…' },
      ],
    },
  ],
});
