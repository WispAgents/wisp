// The notes per task, kept across reloads (a review takes a while) in this plugin's store, and the same in every
// window: the stage undocked in a window of its own makes them, the task's reply box in the main window sends them. A
// change in one window goes to the others over a BroadcastChannel (same origin only), never echoed back.
import type { Json, PluginClient, PluginStore } from '@wisp/client';
import { PINS_MAX, type Pin } from './model.ts';

type All = Readonly<Record<string, readonly Pin[]>>;

interface Pins {
  readonly store: PluginStore<Json>;
  all(): All;
  of(task: string): readonly Pin[];
  /** changes `task`'s notes here and in the other windows */
  update(task: string, f: (cur: readonly Pin[]) => readonly Pin[]): void;
}

// one per plugin client, not per caller: the stage, the tray and the reply box's prompt source share it
const made = new Map<string, Pins>();
const CHANNEL = 'wisp.design.pins';

export function pinsOf(client: PluginClient): Pins {
  const had = made.get(client.id);
  if (had) return had;
  const store = client.defineStore<Json>({
    id: 'design.pins',
    version: 1,
    defaults: {},
    persist: true,
    check: (v) => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Json) : undefined),
  });
  const ch = typeof BroadcastChannel === 'undefined' ? undefined : new BroadcastChannel(CHANNEL);
  if (ch) {
    ch.onmessage = (e: MessageEvent<{ task?: unknown; pins?: unknown }>) => {
      const { task, pins } = e.data ?? {};
      if (typeof task !== 'string' || !Array.isArray(pins)) return;
      store.set((cur) => put(cur as unknown as All, task, pins as Pin[]) as never);
    };
    client.scope.add(() => ch.close());
  }
  const all = (): All => store.value() as unknown as All;
  const pins: Pins = {
    store,
    all,
    of: (task) => all()[task] ?? [],
    update(task, f) {
      const next = f(all()[task] ?? []).slice(-PINS_MAX);
      store.set((cur) => put(cur as unknown as All, task, next) as never);
      ch?.postMessage({ task, pins: next });
    },
  };
  made.set(client.id, pins);
  return pins;
}

function put(all: All, task: string, list: readonly Pin[]): All {
  const next: Record<string, readonly Pin[]> = { ...all };
  if (list.length) next[task] = list;
  else delete next[task];
  return next;
}

// the agent's asks to look (`wisp_preview` open) you dismissed, per task: its last seq
const seenStores = new Map<string, PluginStore<Json>>();
export function seenOf(client: PluginClient): PluginStore<Json> {
  const had = seenStores.get(client.id);
  if (had) return had;
  const store = client.defineStore<Json>({ id: 'design.seen', version: 1, defaults: {}, persist: true, check: (v) => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Json) : undefined) });
  seenStores.set(client.id, store);
  return store;
}
