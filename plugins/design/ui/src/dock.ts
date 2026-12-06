// Docked or undocked (ADR-0180): the stage beside the chat, or in a window of its own (the shell's popOut, a second
// desktop window or a browser popup). The windows tell each other over a BroadcastChannel: the undocked one says
// it's up (the head's Design shows Undocked), and Dock in it, or closing it, puts the stage back beside its task.
import { signal, type Readable } from '@wisp/client';

export { DESIGN_VIEW } from './ids.ts';

const CHANNEL = 'wisp.design.dock';
type Msg = { readonly t: 'up' | 'down'; readonly task: string };

const undockedSet = signal<ReadonlySet<string>>(new Set());
/** The tasks whose stage is in a window of its own now. */
export const undocked: Readable<ReadonlySet<string>> = undockedSet;

// the channel, made on first use (one per window)
const made: { ch?: BroadcastChannel } = {};
const listeners = new Set<(task: string) => void>();
function channel(): BroadcastChannel | undefined {
  if (made.ch || typeof BroadcastChannel === 'undefined') return made.ch;
  const ch = new BroadcastChannel(CHANNEL);
  made.ch = ch;
  ch.onmessage = (e: MessageEvent<Msg>) => {
    const m = e.data;
    if (!m || typeof m.task !== 'string') return;
    const next = new Set(undockedSet());
    if (m.t === 'up') next.add(m.task);
    else {
      next.delete(m.task);
      for (const f of listeners) f(m.task);
    }
    undockedSet(next);
  };
  return ch;
}

/** In the main window: `docked(task)` runs when that task's undocked stage comes back (Dock, or its window closed). */
export function onDocked(f: (task: string) => void): () => void {
  channel();
  listeners.add(f);
  return () => listeners.delete(f);
}

/** In the undocked window: says it's up, and that it's gone when the window closes. */
export function announceUndocked(task: string): () => void {
  const c = channel();
  c?.postMessage({ t: 'up', task } satisfies Msg);
  const bye = (): void => c?.postMessage({ t: 'down', task } satisfies Msg);
  window.addEventListener('pagehide', bye);
  return () => window.removeEventListener('pagehide', bye);
}

/** Dock, in the undocked window: the stage goes back beside its task in the main window, and this window closes. */
export function dockSide(task: string): void {
  channel()?.postMessage({ t: 'down', task } satisfies Msg);
  window.close();
}
