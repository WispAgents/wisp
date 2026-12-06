// Docked or undocked (ADR-0182): the stage beside the chat, or in a window of its own (the shell's popOut, a second
// desktop window or a browser popup). The windows tell each other over a BroadcastChannel: the undocked one says
// it's up (the head's Design shows Undocked), and Dock in it, or closing it, puts the stage back beside its task.
import { signal, type Readable, type Scope } from '@wisp/client';

export { DESIGN_VIEW } from './ids.ts';

const CHANNEL = 'wisp.design.dock';
// up: an undocked stage is open; down: it docked (Dock: back at once); gone: its window went away (closed, or only
// reloading: the main window waits a moment for its up before it takes the stage back); ask: a main window (just
// loaded) asks the undocked ones to say up again
type Msg = { readonly t: 'up' | 'down' | 'gone'; readonly task: string } | { readonly t: 'ask' };
/** How long a window that went away has to come back (a reload) before its stage docks. */
const BACK_MS = 1500;

const undockedSet = signal<ReadonlySet<string>>(new Set());
/** The tasks whose stage is in a window of its own now. */
export const undocked: Readable<ReadonlySet<string>> = undockedSet;

// the channel, made on first use (one per window)
const made: { ch?: BroadcastChannel; scope?: Scope } = {};
const listeners = new Set<(task: string) => void>();
// in an undocked window: the tasks it shows (to say up again when asked)
const mine = new Set<string>();
// in the main window: the stages whose window went away, docking unless it comes back
const waits = new Map<string, () => void>();

const setUndocked = (task: string, up: boolean): void => {
  const next = new Set(undockedSet());
  if (up) next.add(task);
  else next.delete(task);
  undockedSet(next);
};
const docked = (task: string): void => {
  setUndocked(task, false);
  for (const f of listeners) f(task);
};

function channel(): BroadcastChannel | undefined {
  if (made.ch || typeof BroadcastChannel === 'undefined') return made.ch;
  const ch = new BroadcastChannel(CHANNEL);
  made.ch = ch;
  ch.onmessage = (e: MessageEvent<Msg>) => {
    const m = e.data;
    if (!m) return;
    if (m.t === 'ask') {
      for (const task of mine) ch.postMessage({ t: 'up', task } satisfies Msg);
      return;
    }
    if (typeof m.task !== 'string') return;
    const task = m.task;
    waits.get(task)?.();
    waits.delete(task);
    if (m.t === 'up') setUndocked(task, true);
    else if (m.t === 'down' || !made.scope) docked(task);
    else waits.set(task, made.scope.timeout(BACK_MS, () => (waits.delete(task), docked(task))));
  };
  // a window loaded anew: the stages already undocked say so
  ch.postMessage({ t: 'ask' } satisfies Msg);
  return ch;
}

/** In the main window: `f(task)` runs when that task's undocked stage comes back (Dock, or its window closed). The
 *  wait for a window that may only be reloading runs in `scope` (the plugin's: switched off, it ends). */
export function onDocked(scope: Scope, f: (task: string) => void): () => void {
  made.scope = scope;
  channel();
  listeners.add(f);
  return () => listeners.delete(f);
}

/** In the undocked window: says it's up, and that it's gone when the window goes (or the stage leaves it). */
export function announceUndocked(task: string): () => void {
  const c = channel();
  mine.add(task);
  c?.postMessage({ t: 'up', task } satisfies Msg);
  const bye = (): void => {
    if (!mine.delete(task)) return; // said already (Dock)
    c?.postMessage({ t: 'gone', task } satisfies Msg);
  };
  window.addEventListener('pagehide', bye);
  return () => {
    window.removeEventListener('pagehide', bye);
    bye();
  };
}

/** Dock, in the undocked window: the stage goes back beside its task in the main window, and this window closes. */
export function dockSide(task: string): void {
  mine.delete(task);
  channel()?.postMessage({ t: 'down', task } satisfies Msg);
  window.close();
}
