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

const here = (): string => (typeof location === 'undefined' ? '' : location.search);
/** This window's flag: `task` or `side`, else none (the main window). */
const flagOf = (search: string): string | undefined => {
  const f = new URLSearchParams(search).get(SOLO);
  return f === 'task' || f === 'side' ? f : undefined;
};

/** Keeps a window's flag on every address its navigation writes, so a reload is the same window again: navigation
 *  encodes only the place (nav-url.ts), and `?window=task` would fall off at the first click. */
export function keepWindowFlag(url: string, search: string = here()): string {
  const f = flagOf(search);
  return !f || /[?&]window=/.test(url) ? url : `${url}${url.includes('?') ? '&' : '?'}${SOLO}=${f}`;
}

/** Whether this page is a window of its own, a task's or a pane's (`?window=task|side`). */
export const ownWindow = (search: string = here()): boolean => flagOf(search) !== undefined;

/** The app's history in a window of its own: every address it writes keeps the window's flag (`keepWindowFlag`); the
 *  main window's history as it is. */
export function keepWindow(h: HistoryAdapter): HistoryAdapter {
  if (!ownWindow()) return h;
  return { ...h, push: (url) => h.push(keepWindowFlag(url)), replace: (url) => h.replace(keepWindowFlag(url)) };
}
