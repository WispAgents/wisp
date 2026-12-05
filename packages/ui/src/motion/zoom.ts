// A picture opening from its thumbnail into the full-screen viewer and closing back into it (ADR-0165,
// design/mobile-motion.md): the phone looks' container transform. The thumbnail and the viewer's picture share one
// view-transition name for the transition (the thumbnail marked `data-zooming`, the viewer's picture named by the
// look's motion sheet), so the browser grows one into the other. With motion off, and in the browser, it opens and
// closes at once, as before.
import { motionOn, pageTransition } from './page-motion.ts';

const MARK = 'data-zooming';

/** Opens the viewer (`update`) from `thumb`. */
export function zoomOpen(thumb: Element | null | undefined, update: () => void): void {
  if (!thumb || !motionOn()) return update();
  // the old page's picture of the thumbnail is the start; in the new one only the viewer's picture has the name
  thumb.setAttribute(MARK, '');
  void pageTransition('zoom-in', () => {
    thumb.removeAttribute(MARK);
    update();
  }).finally(() => thumb.removeAttribute(MARK));
}

/** Closes the viewer (`update`) into `thumb()`, the thumbnail of the picture it shows now (found once it's closed). */
export function zoomClose(thumb: () => Element | null | undefined, update: () => void): void {
  if (!motionOn()) return update();
  let at: Element | null | undefined;
  void pageTransition('zoom-out', () => {
    update();
    at = thumb();
    at?.setAttribute(MARK, '');
  }).finally(() => at?.removeAttribute(MARK));
}
