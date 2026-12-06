// Whether this page is a side pane's own window (ADR-0182, Design mode undocked). Apart from pop-out.ts, which opens
// one: this is read at start (shell.tsx), that only by the UI that offers Undock, so it stays out of the first screen.

/** The query flag of a pane's own window. */
export const SOLO = 'window';

/** Whether this page is a pane's own window. */
export function soloWindow(search: string = typeof location === 'undefined' ? '' : location.search): boolean {
  return new URLSearchParams(search).get(SOLO) === 'side';
}
