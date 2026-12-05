// The phone apps' overlays leave as they came (ADR-0165, design/mobile-motion.md): a sheet slides down, a dialog, menu or
// popover fades and shrinks toward where it came from, a scrim fades. Solid removes an overlay at once, so just before
// it goes the kit lays a copy of it in the same place (inert, hidden from assistive tech) and lets the look's sheet
// (css/platform/<look>-motion.css, `[data-leaving]`) play its exit on the copy, then drops it. Only while motion is on
// (Settings → Animations) and only in the phone looks: the browser keeps v1's instant close.
import { createComputed, on, onCleanup, type Accessor } from 'solid-js';
import { documentLook } from '../platform/look.ts';
import { motionOn } from './page-motion.ts';

/** `new-task`: the page over the list, closing; `under`: the screen as it was, held under the page opening over it */
export type LeaveKind = 'sheet' | 'dialog' | 'backdrop' | 'menu' | 'listbox' | 'popover' | 'tooltip' | 'context' | 'new-task' | 'under';

/** the longest exit (iOS's sheet); a copy whose animation never ends (a tab in the background) goes then anyway */
const MAX_MS = 700;

/** Plays `el`'s exit on a copy of it, if it is on screen and motion is on. Call it while `el` is still drawn. A surface in
 *  its positioner (a dialog's, Zag's) is copied with it: the look's rules that match through the positioner, and Zag's
 *  placement, come along, and only the surface inside it moves. `within`: an ancestor whose rules the surface needs
 *  (the frame New task sits in): the copy sits in a bare copy of it, its attributes and nothing else. */
export function leave(el: HTMLElement | null | undefined, kind: LeaveKind, within?: HTMLElement): void {
  if (!el?.isConnected || !motionOn()) return;
  const doc = el.ownerDocument;
  if (documentLook(doc) === 'web') return;
  const r = el.getBoundingClientRect();
  if (r.width === 0 || r.height === 0) return;
  const wrap = within ?? (el.parentElement && POSITIONERS.has(el.parentElement.getAttribute('data-kit') ?? '') ? el.parentElement : undefined);
  const ghost = (within ? within.cloneNode(false) : (wrap ?? el).cloneNode(true)) as HTMLElement;
  // within: each box from `within` down to `el`, bare, then `el`'s copy (the one that moves)
  let moving: Element | null = wrap ? ghost.firstElementChild : ghost;
  if (within) {
    const chain: HTMLElement[] = [];
    for (let n = el.parentElement; n && n !== within; n = n.parentElement) chain.unshift(n);
    let at: HTMLElement = ghost;
    for (const n of chain) at = at.appendChild(n.cloneNode(false) as HTMLElement);
    moving = at.appendChild(el.cloneNode(true) as HTMLElement);
  }
  for (const n of [ghost, ...ghost.querySelectorAll('[id]')]) n.removeAttribute('id');
  // a dialog the look draws as a sheet (the iPhone's confirms) leaves as a sheet: down, not a fade
  const as = kind === 'dialog' && el.getAttribute('data-kit') === 'sheet' ? 'sheet' : kind;
  ghost.setAttribute('data-leaving', as);
  if (wrap) ghost.setAttribute('data-leave-wrap', '');
  ghost.setAttribute('aria-hidden', 'true');
  ghost.inert = true;
  if (!wrap) {
    ghost.style.setProperty('--k-leave-x', `${r.left}px`);
    ghost.style.setProperty('--k-leave-y', `${r.top}px`);
    ghost.style.setProperty('--k-leave-w', `${r.width}px`);
    ghost.style.setProperty('--k-leave-h', `${r.height}px`);
  }
  // a scrim's copy goes under every other copy (one z-index for all: the later one wins), whichever left first; a
  // page's copy left under the next one (`under`) goes first too
  if (as === 'backdrop' || as === 'under') doc.body.prepend(ghost);
  else doc.body.append(ghost);
  const drop = (): void => ghost.remove();
  const name = moving ? (doc.defaultView?.getComputedStyle(moving).animationName ?? 'none') : 'none';
  if (name === 'none' || name === '') return drop();
  ghost.addEventListener('animationend', (e) => e.target === moving && drop());
  doc.defaultView?.setTimeout(drop, MAX_MS);
}

/** the boxes that place a surface: the dialog's and sheet's, Zag's floating one */
const POSITIONERS = new Set(['dialog-positioner', 'positioner']);

/** In a ref: `el` leaves when its owner is disposed (the overlay unmounts). Solid disposes a portal's content before it
 *  takes the portal's box away, so `el` is still drawn then. */
export function leavesOnCleanup(el: HTMLElement, kind: LeaveKind): void {
  onCleanup(() => leave(el, kind));
}

/** An overlay that stays mounted and hides (Zag's menus, lists and popovers): it leaves as `open` turns false, before
 *  the DOM follows (a computed runs before render effects, so its rows are still there). */
export function leavesOnClose(open: Accessor<boolean>, el: () => HTMLElement | undefined, kind: LeaveKind): void {
  createComputed(on(open, (now, was) => void (was && !now && leave(el(), kind)), { defer: true }));
}
