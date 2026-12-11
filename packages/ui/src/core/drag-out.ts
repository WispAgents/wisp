// Dragging an item out of the window (ADR-0211: a task row dragged out opens that task in a window of its own). It
// rides on the item's own drag (reorder.ts) rather than a second one: a drop inside the window is the list's as
// before (a reorder, or nothing); only a drag that ends past the window's edge, with nothing there taking it, is "out".
import { noPreview, type ReorderAttrs } from './reorder.ts';

/** What a drag's end says about where it ended. */
export interface DragEnd {
  readonly clientX: number;
  readonly clientY: number;
  readonly screenX: number;
  readonly screenY: number;
  /** what the drop target took it as: 'none' when nothing did (dropped on the desktop, or cancelled) */
  readonly dropEffect: string;
}

/** The window as the test reads it. */
export interface WindowBox {
  readonly innerWidth: number;
  readonly innerHeight: number;
  readonly screenX: number;
  readonly screenY: number;
  readonly outerWidth: number;
  readonly outerHeight: number;
}

/** Whether a drag ended outside the window with nothing taking it. Browsers differ: Chrome and WebKit give the end's
 *  page point (past the edge when outside), Firefox gives 0,0 there but a true screen point, so either one past the
 *  window counts; `left` (the drag last left the document for nowhere) breaks a 0,0 tie. Pure. */
export function endedOutside(e: DragEnd, w: WindowBox, left: boolean): boolean {
  if (e.dropEffect !== 'none') return false;
  const pagePast = e.clientX < 0 || e.clientY < 0 || e.clientX >= w.innerWidth || e.clientY >= w.innerHeight;
  if (pagePast) return true;
  const zero = e.clientX === 0 && e.clientY === 0;
  if (!zero || !left) return false;
  const screenPast = e.screenX < w.screenX || e.screenY < w.screenY || e.screenX >= w.screenX + w.outerWidth || e.screenY >= w.screenY + w.outerHeight;
  return screenPast || (e.screenX === 0 && e.screenY === 0);
}

/** The drag type of an item that only drags out (no list takes it). */
const OUT = 'application/x-wisp-drag-out';

/** `inner` (an item's reorder attributes, or none) plus: dragged out of the window, `onOut` runs. An item that didn't
 *  drag before becomes draggable for this alone; one that reorders keeps its reorder untouched. */
export function withDragOut(inner: ReorderAttrs | undefined, onOut: () => void): ReorderAttrs {
  let left = false;
  let stop: (() => void) | undefined;
  const track = (): void => {
    const doc = typeof document === 'undefined' ? undefined : document;
    if (!doc) return;
    const over = (): void => void (left = false);
    const leave = (e: DragEvent): void => void (e.relatedTarget === null && (left = true));
    doc.addEventListener('dragover', over, true);
    doc.addEventListener('dragleave', leave, true);
    stop = () => {
      doc.removeEventListener('dragover', over, true);
      doc.removeEventListener('dragleave', leave, true);
    };
  };
  return {
    ...inner,
    draggable: true,
    onDragStart: (e: DragEvent) => {
      if (inner?.onDragStart) inner.onDragStart(e);
      else {
        e.dataTransfer?.setData(OUT, '');
        if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
        noPreview(e);
        (e.currentTarget as HTMLElement | null)?.setAttribute('data-dragging', '');
      }
      left = false;
      stop?.();
      track();
    },
    onDragEnd: (e?: DragEvent) => {
      if (inner?.onDragEnd) inner.onDragEnd(e);
      else (e?.currentTarget as HTMLElement | null | undefined)?.removeAttribute('data-dragging');
      stop?.();
      stop = undefined;
      if (e && typeof window !== 'undefined' && endedOutside({ clientX: e.clientX, clientY: e.clientY, screenX: e.screenX, screenY: e.screenY, dropEffect: e.dataTransfer?.dropEffect ?? 'none' }, window, left)) onOut();
    },
  };
}
