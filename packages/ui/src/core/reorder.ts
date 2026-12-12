// Dragging items of one list into your own order (v1 #772, the project chips): HTML drag and drop between items that
// share a list, and Alt+←/→ (Alt+↑/↓ in a column) on a focused item for the keyboard. The list says where an item
// went with `onReorder(id, before)`: before the item `before`, or at the end when it's undefined. Nothing moves in the
// DOM here: the list re-renders in its new order (keyed, so nodes move in place).

export type OnReorder = (id: string, before: string | undefined) => void;

/** What an item gets: drag handlers and its key for moving. */
export interface ReorderAttrs {
  readonly draggable?: boolean;
  readonly 'data-reorder'?: string;
  readonly onDragStart?: (e: DragEvent) => void;
  readonly onDragOver?: (e: DragEvent) => void;
  readonly onDragLeave?: (e: DragEvent) => void;
  readonly onDrop?: (e: DragEvent) => void;
  readonly onDragEnd?: (e?: DragEvent) => void;
  readonly onKeyDown?: (e: KeyboardEvent) => void;
}

/** The drag carries its item on the event, under a type naming its list (a type is readable during dragover). */
const typeOf = (list: string): string => `application/x-wisp-reorder-${list.toLowerCase().replace(/[^a-z0-9.-]/g, '-')}`;
const ours = (e: DragEvent, list: string): boolean => [...(e.dataTransfer?.types ?? [])].includes(typeOf(list));

/** Which side of `el` the pointer is on: its far half drops after it, so the last place is reachable (owner
 *  2026-12-10: with two rows the first could never be dragged under the second). A row list splits top/bottom; items
 *  laid out in a row (project chips, toolbar items: a sibling on the same line) split left/right. */
function side(e: DragEvent, el: HTMLElement): 'before' | 'after' {
  const r = el.getBoundingClientRect();
  const sib = el.nextElementSibling ?? el.previousElementSibling;
  const across = sib !== null && Math.abs(sib.getBoundingClientRect().top - r.top) < r.height / 2;
  const mid = across ? r.left + r.width / 2 : r.top + r.height / 2;
  return (across ? e.clientX : e.clientY) > mid ? 'after' : 'before';
}

/** No drag preview: the browser's snapshot of the item drew its rounded hover box under the pointer (owner
 *  2026-12-10). The item dims in place (`data-dragging`) and the accent line shows where it lands. Made at load, so
 *  it's decoded before the first dragstart (WebKit falls back to the snapshot for an image still loading). */
const blank: HTMLImageElement | undefined =
  typeof Image === 'undefined' ? undefined : Object.assign(new Image(1, 1), { src: 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7' });

/** Drops the browser's snapshot of the dragged item (see `blank`). */
export function noPreview(e: DragEvent): void {
  if (blank) e.dataTransfer?.setDragImage?.(blank, 0, 0);
}

/** The attributes that make item `id` of list `list` (its ids in order: `ids()`) draggable; none without `on`. */
export function reorderable(list: string, id: string, ids: () => readonly string[], on: OnReorder | undefined): ReorderAttrs {
  if (!on) return {};
  const after = (step: number): void => {
    const all = ids();
    const i = all.indexOf(id);
    if (i < 0) return;
    const j = Math.max(0, Math.min(all.length - 1, i + step));
    if (j === i) return;
    on(id, step > 0 ? all[j + 1] : all[j]);
  };
  return {
    draggable: true,
    'data-reorder': '',
    onDragStart: (e: DragEvent) => {
      e.dataTransfer?.setData(typeOf(list), id);
      if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
      noPreview(e);
      (e.currentTarget as HTMLElement | null)?.setAttribute('data-dragging', '');
    },
    onDragOver: (e: DragEvent) => {
      if (!ours(e, list)) return;
      e.preventDefault();
      const el = e.currentTarget as HTMLElement;
      el.dataset['dropOn'] = side(e, el);
    },
    onDragLeave: (e: DragEvent) => {
      delete (e.currentTarget as HTMLElement).dataset['dropOn'];
    },
    onDrop: (e: DragEvent) => {
      const el = e.currentTarget as HTMLElement;
      delete el.dataset['dropOn'];
      if (!ours(e, list)) return;
      const moved = e.dataTransfer?.getData(typeOf(list)) ?? '';
      e.preventDefault();
      if (!moved || moved === id) return;
      if (side(e, el) === 'before') return on(moved, id);
      // after `id`: before whatever follows it once `moved` is out of the way (undefined = the end)
      const rest = ids().filter((x) => x !== moved);
      const i = rest.indexOf(id);
      on(moved, i < 0 ? id : rest[i + 1]);
    },
    onDragEnd: (e?: DragEvent) => {
      (e?.currentTarget as HTMLElement | null | undefined)?.removeAttribute('data-dragging');
    },
    onKeyDown: (e: KeyboardEvent) => {
      if (!e.altKey) return;
      const step = e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : 0;
      if (!step) return;
      e.preventDefault();
      after(step);
    },
  };
}

/** Where `id` goes in `ids` after `onReorder(id, before)`, for a list that keeps its own order. */
export function reordered(ids: readonly string[], id: string, before: string | undefined): string[] {
  const rest = ids.filter((x) => x !== id);
  const i = before === undefined ? -1 : rest.indexOf(before);
  rest.splice(i < 0 ? rest.length : i, 0, id);
  return rest;
}
