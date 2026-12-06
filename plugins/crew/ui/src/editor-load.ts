// The crew editor's chunk, apart so the phone's Crew tab can fetch it while it is idle (R3-08: the Add member sheet
// came up empty for ~0.5 s on its first open while the chunk loaded) and index.ts can still register it lazily.
import { lazy } from 'solid-js';

export const CrewEditorView = lazy(() => import('./CrewEditor.tsx'));

/** Fetches the editor once the page is idle: its first open then draws at once. */
export function preloadEditor(): void {
  const go = (): void => void CrewEditorView.preload();
  if (typeof requestIdleCallback === 'function') requestIdleCallback(go, { timeout: 2000 });
  else go();
}
