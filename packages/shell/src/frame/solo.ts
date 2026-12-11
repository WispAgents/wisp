// Whether this page is a window of its own (ADR-0182, Design mode undocked: one side pane; ADR-0211, a task undocked:
// one task, without the rail and the list). Apart from pop-out.ts, which opens one: this is read at start (shell.tsx),
// that only by the UI that offers Undock, so it stays out of the first screen.
import type { HistoryAdapter } from '@wisp/client';

/** The query flag of a pane's or a task's own window. */
export const SOLO = 'window';

/** Whether this page is a side pane's own window (`?window=side`). */
export function soloWindow(search: string = typeof location === 'undefined' ? '' : location.search): boolean {
  return new URLSearchParams(search).get(SOLO) === 'side';
}

/** Whether this page is a task's own window (`?window=task`, ADR-0211). */
export function taskWindow(search: string = typeof location === 'undefined' ? '' : location.search): boolean {
  return new URLSearchParams(search).get(SOLO) === 'task';
}

/** Keeps a window's flag on every address its navigation writes, so a reload is the same window again: navigation
 *  encodes only the place (nav-url.ts), and `?window=task` would fall off at the first click. */
export function keepWindowFlag(url: string, search: string = typeof location === 'undefined' ? '' : location.search): string {
  const flag = new URLSearchParams(search).get(SOLO);
  if (flag !== 'task' && flag !== 'side') return url;
  const q = url.indexOf('?');
  const params = new URLSearchParams(q < 0 ? '' : url.slice(q + 1));
  if (params.get(SOLO) === flag) return url;
  params.set(SOLO, flag);
  return `${q < 0 ? url : url.slice(0, q)}?${params.toString()}`;
}

/** Whether this page is a window of its own, a task's or a pane's (`?window=task|side`). */
export function ownWindow(search: string = typeof location === 'undefined' ? '' : location.search): boolean {
  return soloWindow(search) || taskWindow(search);
}

/** The app's history in a window of its own: every address it writes keeps the window's flag (`keepWindowFlag`); the
 *  main window's history as it is. */
export function keepWindow(h: HistoryAdapter): HistoryAdapter {
  if (!ownWindow()) return h;
  return { ...h, push: (url) => h.push(keepWindowFlag(url)), replace: (url) => h.replace(keepWindowFlag(url)) };
}

// Dock (ADR-0211): the task window asks the main window to open its task, then closes. A BroadcastChannel, as Design
// mode's dock.ts: same origin, every window of this wisp hears it.
const DOCK = 'wisp.task.dock';
type DockMsg = { readonly t: 'open'; readonly task: string };

/** In a main window: `open(task)` runs when a task window docks. Returns the stop. */
export function onTaskDocked(open: (task: string) => void): () => void {
  if (typeof BroadcastChannel === 'undefined') return () => undefined;
  const ch = new BroadcastChannel(DOCK);
  ch.onmessage = (e: MessageEvent<DockMsg>) => {
    const m = e.data;
    if (m && m.t === 'open' && typeof m.task === 'string' && m.task) open(m.task);
  };
  return () => ch.close();
}

/** In a task window: the task goes back to the main window, and this window closes. */
export function dockTask(task: string): void {
  if (typeof BroadcastChannel !== 'undefined') {
    const ch = new BroadcastChannel(DOCK);
    ch.postMessage({ t: 'open', task } satisfies DockMsg);
    ch.close();
  }
  window.close();
}
