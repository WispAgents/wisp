// The frame's resize grips' drag (grip-drag.ts), loaded after the first screen (ADR-0216, ADR-0213's named cut):
// `preloadControls()` fetches it once the first screen is up, so a press almost always finds it here. One that comes
// first is kept (no text selection starts) and drags from where it was pressed as the chunk lands, while the pointer
// is still down.
import { lazyPart } from '../controls/lazy-part.ts';

export const gripDrag = lazyPart(() => import('./grip-drag.ts'));

/** A grip's press handler, as `drag(width, dir, report)` from grip-drag.ts. */
export function drag(width: () => number | undefined, dir: 1 | -1, report: (px: number, done: boolean) => void): (e: PointerEvent) => void {
  return (e) => {
    const m = gripDrag.ready();
    if (m) return m.drag(width, dir, report)(e);
    if (e.button !== 0 || !e.isPrimary) return;
    const grip = e.currentTarget as HTMLElement;
    e.preventDefault();
    // let go before it landed: nothing moved, so nothing starts (a late drag would wait for a release that came)
    let up = false;
    const letGo = (ev: PointerEvent): void => void (ev.pointerId === e.pointerId && (up = true));
    window.addEventListener('pointerup', letGo);
    window.addEventListener('pointercancel', letGo);
    void gripDrag.load().then((l) => {
      window.removeEventListener('pointerup', letGo);
      window.removeEventListener('pointercancel', letGo);
      if (!up) l.drag(width, dir, report)(e, grip);
    });
  };
}
