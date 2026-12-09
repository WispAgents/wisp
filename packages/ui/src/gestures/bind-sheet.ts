// A phone sheet's drag (ADR-0065 build step 7, design/mobile.md §A.4): down closes it or steps it to a smaller detent,
// up grows it. Apart from the touch binders (binders.ts, on the phone's first screen) because only an open sheet needs
// it: phone.tsx (the sheet's own chunk) imports it, useSheetDrag loads it (phone first-screen JS budget, 2026-12-09).
// Touch events, not pointer events, and bind.ts's rules, as bind-vertical.ts.
import { swipePhase, swipeSpeed } from '../shell-list/swipe-math.ts';
import { sheetCloses, sheetProgress } from './gesture-math.ts';
import { all, listen, owns } from './bind.ts';
import type { GestureHost } from './host.tsx';

const pointOf = (e: TouchEvent): { x: number; y: number } | undefined => {
  const t = e.touches[0] ?? e.changedTouches[0];
  return t ? { x: t.clientX, y: t.clientY } : undefined;
};

// -------------------------------------------------------------------------------------------------------------------
// A sheet dragged down: past SHEET_CLOSE of its height (or a flick) it closes; the caller keeps the draft. The drag
// starts only while the sheet's own content sits at its top, so scrolling the sheet stays a scroll.

export interface SheetDragOptions {
  readonly host: GestureHost;
  readonly onClose: () => void;
  /** how far the sheet follows (px, 0 when it springs back) and how near closing it is (0…1 at the line) */
  readonly onDrag: (dy: number, progress: number) => void;
  /** the sheet's scrolling content, when it has one */
  readonly content?: () => HTMLElement | undefined;
  /** an iOS sheet below its largest detent: a drag up past the line (or a flick up) grows it (step 5) */
  readonly onLift?: () => void;
  /** whether a drag up may grow it now (asked as the drag starts; at its largest a drag up scrolls the content) */
  readonly canLift?: () => boolean;
}

const isGrabber = (t: EventTarget | null): boolean => t instanceof Element && t.closest("[data-kit='sheet-handle']") !== null;

/** Whether a box between `target` and the sheet is scrolled down: the finger scrolls it back up first. A pane with
 *  its own scroller (the side pane's Terminal, a long diff) isn't the sheet's body, and its swipe back through the
 *  output dragged the sheet shut (phone QA 2026-12-09). One read per box, on touch start only. */
function scrolledInside(target: EventTarget | null, sheet: HTMLElement): boolean {
  for (let el = target instanceof Element ? target : null; el && el !== sheet; el = el.parentElement) if (el.scrollTop > 0) return true;
  return false;
}

export function bindSheetDrag(sheet: HTMLElement, o: SheetDragOptions): () => void {
  let tr: { x: number; y: number; h: number; mode: 'pending' | 'drag' | 'lift'; armed: boolean; scrolled: boolean; samples: { x: number; t: number }[] } | undefined;
  const end = (): void => {
    if (tr && tr.mode !== 'pending') o.onDrag(0, 0);
    tr = undefined;
  };
  return all([
    listen(
      sheet,
      'touchstart',
      (e) => {
        tr = undefined;
        const at = pointOf(e);
        // controls keep their touches, but the grabber is what a finger drags a sheet by (a button only for its tap and a
        // screen reader's Close: IOS-17)
        if (!at || e.touches.length > 1 || (owns(e.target) && !isGrabber(e.target))) return;
        // scrolled content scrolls back up before the sheet moves down; a drag up still grows the sheet first (UIKit)
        const scrolled = (o.content?.()?.scrollTop ?? 0) > 0 || scrolledInside(e.target, sheet);
        if (scrolled && !(o.onLift && (o.canLift?.() ?? true))) return;
        tr = { ...at, h: sheet.getBoundingClientRect().height, mode: 'pending', armed: false, scrolled, samples: [{ x: at.y, t: e.timeStamp }] };
      },
      { passive: true },
    ),
    listen(
      sheet,
      'touchmove',
      (e) => {
        const at = pointOf(e);
        if (!tr || !at) return;
        // a box inside took the swipe (the terminal hands a full-screen program its scroll): it keeps the finger
        if (e.defaultPrevented && tr.mode === 'pending') return void (tr = undefined);
        const dy = at.y - tr.y;
        if (tr.mode === 'pending') {
          const phase = swipePhase(at.x - tr.x, dy);
          if (phase === 'swipe' || (phase === 'scroll' && dy < 0 && !(o.onLift && (o.canLift?.() ?? true))) || (phase === 'scroll' && dy > 0 && tr.scrolled)) return void (tr = undefined);
          if (phase !== 'scroll') return;
          tr.mode = dy < 0 ? 'lift' : 'drag';
        }
        if (e.cancelable) e.preventDefault();
        // swipeSpeed reads `x`: here it carries the vertical position
        tr.samples.push({ x: at.y, t: e.timeStamp });
        if (tr.samples.length > 12) tr.samples.shift();
        if (tr.mode === 'lift') return void o.onDrag(Math.min(0, dy), 0);
        const p = sheetProgress(dy, tr.h);
        o.onDrag(Math.max(0, dy), p);
        const armed = p >= 1;
        if (armed !== tr.armed) {
          tr.armed = armed;
          if (armed) o.host.haptic('select');
        }
      },
      { passive: false },
    ),
    listen(sheet, 'touchend', (e) => {
      const t = tr;
      const at = pointOf(e);
      end();
      if (t?.mode === 'drag' && at && sheetCloses(at.y - t.y, t.h, swipeSpeed(t.samples))) o.onClose();
      else if (t?.mode === 'lift' && at && sheetCloses(t.y - at.y, t.h, -swipeSpeed(t.samples))) o.onLift?.();
    }),
    listen(sheet, 'touchcancel', end),
  ]);
}
