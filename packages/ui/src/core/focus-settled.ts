// A field a surface focuses as it opens (a new crew member's Name): on a phone the focus brings the keyboard up, so it
// waits for the sheet to have slid in. R4-02: focused at once, the keyboard came up over the page before the sheet was
// drawn, the window shrank under a sheet still sliding up (seen scrolled to its lower half), then it snapped to its top.
// The browser's dialog focuses at once, as before (the first keys typed land in the field).

/** The surfaces whose opening a focus waits for. */
const SURFACE = "[data-kit='sheet'], [data-kit='dialog']";

/** At most this long (ms) for a surface's opening to start, then to end: the field is focused anyway. */
export const SETTLE_MAX_MS = 900;

/** Focuses `el` (no scroll) now, or on a phone once the surface it sits in has finished its opening animation (it may
 *  not have started yet when the field mounts: the sheet's styles land a moment later). */
export function focusWhenSettled(el: HTMLElement): void {
  return settle(el, phoneLook(el) ? el.closest<HTMLElement>(SURFACE) : null);
}

const phoneLook = (el: HTMLElement): boolean => /^(android|ios)$/.test(el.ownerDocument.documentElement.getAttribute('data-platform') ?? '');

function settle(el: HTMLElement, surface: HTMLElement | null): void {
  let done = false;
  const go = (): void => {
    if (done) return;
    done = true;
    if (el.isConnected) el.focus({ preventScroll: true });
  };
  if (!surface || el.ownerDocument.defaultView?.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return go();
  const own = (e: Event): boolean => e.target === surface;
  const end = (e: Event): void => {
    if (!own(e)) return;
    surface.removeEventListener('animationend', end);
    surface.removeEventListener('animationcancel', end);
    go();
  };
  surface.addEventListener('animationend', end);
  surface.addEventListener('animationcancel', end);
  // a one-shot cap that only focuses a still-connected field, like motion/leave.ts's
  el.ownerDocument.defaultView?.setTimeout(go, SETTLE_MAX_MS);
}

/** Whether a focus there brings a phone's keyboard up. */
const typing = (el: HTMLElement): boolean => el.isContentEditable || el.tagName === 'TEXTAREA' || (el.tagName === 'INPUT' && !/^(checkbox|radio|button|submit|range|color|file|hidden)$/.test((el as HTMLInputElement).type));

/**
 * A phone sheet's first focus (R4-02): a field there is focused once the sheet has slid in (focusWhenSettled), the sheet
 * itself until then, so the keyboard never comes up over a sheet not drawn yet. Anything else as it was.
 */
export function sheetFirstFocus(target: HTMLElement | null | undefined, surface: HTMLElement | undefined): HTMLElement | null | undefined {
  if (!target || !surface?.matches("[data-kit='sheet']") || !typing(target) || !phoneLook(target)) return target;
  settle(target, surface);
  return surface;
}
