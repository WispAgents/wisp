// The notes per task, kept across reloads (a review takes a while) in this plugin's store, and the same in every
// window: the stage undocked in a window of its own makes them, the task's reply box in the main window sends them. A
// change in one window goes to the others over a BroadcastChannel (same origin only), never echoed back, as what it
// changed (the pins it set, the ids it dropped): two windows changing different pins at once both keep theirs, where
// a whole list would have put back the other window's older copy (a note marked sent turning draft again).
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
    ch.onmessage = (e: MessageEvent<{ task?: unknown; set?: unknown; drop?: unknown }>) => {
      const { task, set, drop } = e.data ?? {};
      if (typeof task !== 'string' || !Array.isArray(set) || !Array.isArray(drop)) return;
      store.set((cur) => put(cur as unknown as All, task, apply((cur as unknown as All)[task] ?? [], set as Pin[], new Set(drop as string[]))) as never);
    };
    client.scope.add(() => ch.close());
  }
  // switched off: the next pinsOf (switched on again) makes a new store and channel; this one's channel is closed
  client.scope.add(() => made.delete(client.id));
  // a task's notes nobody touched for a month (a task long done or deleted) go: screenshots are big
  void store.ready.then(() => {
    const cur = store.value() as unknown as All;
    const kept = prune(cur, Date.now());
    if (kept !== cur) store.set(kept as never);
  });
  const all = (): All => store.value() as unknown as All;
  const pins: Pins = {
    store,
    all,
    of: (task) => all()[task] ?? [],
    update(task, f) {
      const cur = all()[task] ?? [];
      const next = f(cur).slice(-PINS_MAX);
      store.set((c) => put(c as unknown as All, task, next) as never);
      const was = new Set(cur);
      const ids = new Set(next.map((p) => p.id));
      ch?.postMessage({ task, set: next.filter((p) => !was.has(p)), drop: cur.filter((p) => !ids.has(p.id)).map((p) => p.id) });
    },
  };
  made.set(client.id, pins);
  return pins;
}

/** Another window's change on this window's list: its pins set in place (new ones at the end, in number order), its
 *  dropped ids gone. */
export function apply(list: readonly Pin[], set: readonly Pin[], drop: ReadonlySet<string>): readonly Pin[] {
  const by = new Map(set.map((p) => [p.id, p]));
  const kept = list.filter((p) => !drop.has(p.id)).map((p) => by.get(p.id) ?? p);
  const had = new Set(kept.map((p) => p.id));
  return [...kept, ...set.filter((p) => !had.has(p.id) && !drop.has(p.id))].sort((a, b) => a.n - b.n).slice(-PINS_MAX);
}

const MONTH = 30 * 24 * 3600 * 1000;
/** The tasks whose newest note is under a month old. */
export function prune(all: All, now: number): All {
  const next: Record<string, readonly Pin[]> = {};
  for (const [task, list] of Object.entries(all)) if (list.some((p) => now - p.at < MONTH)) next[task] = list;
  return Object.keys(next).length === Object.keys(all).length ? all : next;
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
  client.scope.add(() => seenStores.delete(client.id));
  return store;
}
