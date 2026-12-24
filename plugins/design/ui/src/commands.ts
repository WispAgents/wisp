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

/** The agent's ask to look at the page, answered: no app of yours shows it again. */
export const previewAnswered = defineCommand<{ key: EntityKey; seq: number }>({
  id: 'terminal.preview.answered',
  owner: (a) => a.key,
  wire: (a) => ({ id: bare(a.key), seq: a.seq }),
  optimistic: 'none',
  pending: 'the card goes at once (seenOf)',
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

// ---- wisp.devices (ADR-0188): a simulator in the stage's place, through its commands ----

export interface DeviceInfo {
  readonly id: string;
  readonly platform: 'ios' | 'android';
  readonly kind: 'simulator' | 'emulator' | 'phone';
  readonly name: string;
  readonly os: string;
  readonly power: 'booted' | 'booting' | 'shutdown';
}
export interface DeviceList {
  readonly devices: readonly DeviceInfo[];
  readonly on: boolean;
  readonly hints: readonly string[];
}
export interface DeviceOpened {
  readonly stream: string;
  readonly width: number;
  readonly height: number;
  readonly orientation: string;
  readonly turn: number;
  /** `mjpeg` (iOS: an image shows it) or `h264` (Android: scrcpy's packets, decoded in the page) */
  readonly codec: string;
}
export interface DeviceApp {
  readonly id: string;
  readonly name: string;
}
export interface DeviceInputArgs {
  readonly id: string;
  readonly kind: 'touch' | 'button' | 'text' | 'key' | 'scroll';
  readonly phase?: 'begin' | 'move' | 'end';
  readonly x?: number;
  readonly y?: number;
  readonly dx?: number;
  readonly dy?: number;
  readonly value?: string;
}
export interface DeviceControlArgs {
  readonly id: string;
  readonly action: 'home' | 'back' | 'apps' | 'rotate' | 'appearance' | 'location' | 'push' | 'permission' | 'url' | 'launch';
  readonly value?: string;
  readonly app?: string;
  readonly service?: string;
}
/** One element of a device's accessibility tree (serve-sim's `ax`), frames in points as the screen is seen. */
export interface AxNode {
  readonly type?: string;
  readonly AXLabel?: string | null;
  readonly AXValue?: string | null;
  readonly AXUniqueId?: string | null;
  readonly role_description?: string;
  readonly frame?: { readonly x: number; readonly y: number; readonly width: number; readonly height: number };
  readonly children?: readonly AxNode[];
}

// the devices are this computer's: the task's key only says which wisp answers
type On<T> = T & { readonly key: EntityKey };
const strip = <T extends { key: EntityKey }>(a: T): Omit<T, 'key'> => {
  const { key: _k, ...rest } = a;
  return rest;
};

export const deviceList = defineCommand<{ key: EntityKey }, DeviceList>({
  id: 'devices.list',
  owner: (a) => a.key,
  wire: () => ({}),
  optimistic: 'none',
  pending: 'the target menu says Loading',
});
export const deviceBoot = defineCommand<On<{ id: string }>, { ok: boolean }>({
  id: 'devices.boot',
  owner: (a) => a.key,
  wire: strip,
  optimistic: 'none',
  pending: 'the stage says Starting',
});
export const deviceOpen = defineCommand<On<{ id: string }>, DeviceOpened>({
  id: 'devices.open',
  owner: (a) => a.key,
  wire: strip,
  optimistic: 'none',
  pending: 'the stage says Starting',
});
export const deviceInput = defineCommand<On<DeviceInputArgs>, { ok: boolean }>({
  id: 'devices.input',
  owner: (a) => a.key,
  wire: strip,
  optimistic: 'none',
  pending: 'none: the screen itself shows the touch a frame later',
});
export const deviceControl = defineCommand<On<DeviceControlArgs>, { ok: boolean }>({
  id: 'devices.control',
  owner: (a) => a.key,
  wire: strip,
  optimistic: 'none',
  pending: 'the pressed control, or the button in its dialog',
});
export const deviceUi = defineCommand<On<{ id: string }>, readonly AxNode[]>({
  id: 'devices.ui',
  owner: (a) => a.key,
  wire: strip,
  optimistic: 'none',
  pending: 'the note appears at once; its element follows',
});
export const deviceShow = defineCommand<On<{ session: string; id: string }>, { ok: boolean }>({
  id: 'devices.show',
  owner: (a) => a.key,
  wire: strip,
  optimistic: 'none',
  pending: 'the stage has already switched; this keeps the pick on the task for its other windows and its agent',
});
export const deviceApps = defineCommand<On<{ id: string }>, readonly DeviceApp[]>({
  id: 'devices.apps',
  owner: (a) => a.key,
  wire: strip,
  optimistic: 'none',
  pending: 'the app list in the dialog says Loading',
});
