// Where a prompt's @ and / menu goes (v1 slash.js: "right under the caret" in New task, over the box in a reply): at the
// caret's line, kept inside what the user can see. On a phone that's the visual viewport (the keyboard takes the rest),
// so the menu flips to the side with room and is never taller than that room. Pure; `caretBox` measures the caret.

export interface CaretBox {
  /** the caret's left edge, its line's top and bottom, in the page's (layout viewport) coordinates */
  readonly x: number;
  readonly top: number;
  readonly bottom: number;
}

export interface ViewBox {
  readonly left: number;
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
}

export interface SuggestPlace {
  /** the menu's left edge and its line (its top when `down`, its bottom when `up`), from the menu's positioned parent */
  readonly x: number;
  readonly y: number;
  readonly dir: 'down' | 'up';
  /** the tallest it may be and still be seen */
  readonly max: number;
}

/** A menu is worth keeping on its preferred side while that side fits about four rows. */
export const ROOM_MIN = 160;
/** the gap to the caret's line and to the screen's edges */
export const GAP = 6;
const EDGE = 8;

export function placeSuggest(o: {
  readonly caret: CaretBox;
  /** the positioned parent's top-left, same coordinates as the caret */
  readonly parent: { readonly left: number; readonly top: number };
  readonly view: ViewBox;
  /** the menu's own width */
  readonly width: number;
  readonly want: 'above' | 'below';
}): SuggestPlace {
  const { caret, parent, view } = o;
  const below = Math.floor(view.bottom - caret.bottom - GAP - EDGE);
  const above = Math.floor(caret.top - view.top - GAP - EDGE);
  const dir: 'down' | 'up' = o.want === 'below' ? (below >= ROOM_MIN || below >= above ? 'down' : 'up') : above >= ROOM_MIN || above >= below ? 'up' : 'down';
  const left = Math.max(view.left + EDGE, Math.min(caret.x, view.right - EDGE - o.width));
  const line = dir === 'down' ? caret.bottom + GAP : caret.top - GAP;
  return { x: Math.round(left - parent.left), y: Math.round(line - parent.top), dir, max: Math.max(0, dir === 'down' ? below : above) };
}

/** Where the caret of a text box is: an invisible copy of the box (all its computed style) with the text up to the caret,
 * then a mark. Read only while a menu is open (one layout per keystroke there, none elsewhere). */
export function caretBox(box: HTMLTextAreaElement, at: number): CaretBox {
  const css = getComputedStyle(box);
  const copy = document.createElement('div');
  for (const k of css) copy.style.setProperty(k, css.getPropertyValue(k));
  copy.style.cssText += ';position:absolute;visibility:hidden;top:0;left:-9999px;height:auto;white-space:pre-wrap';
  const mark = document.createElement('span');
  mark.textContent = '\u200b';
  copy.append(box.value.slice(0, at), mark);
  document.body.append(copy);
  const r = box.getBoundingClientRect();
  // offsets count from inside the copy's border, the box's rect from outside its own; a caret scrolled out of the box
  // stays at its edge
  const x = r.left + box.clientLeft + mark.offsetLeft - box.scrollLeft;
  const y = (v: number): number => Math.max(r.top, Math.min(v, r.bottom));
  const top = r.top + box.clientTop + mark.offsetTop - box.scrollTop;
  const lh = mark.offsetHeight;
  copy.remove();
  return { x: Math.min(x, r.right), top: y(top), bottom: y(top + lh) };
}

/** What the user can see of a menu inside `from`: the visual viewport (a phone's keyboard and pinch zoom shrink it),
 * cut by every ancestor that clips (a scrolling task body clips the reply box's menu at its top), in page coordinates. */
export function seenBox(from: Element): ViewBox {
  const v = window.visualViewport;
  let box: ViewBox = v ? { left: v.offsetLeft, top: v.offsetTop, right: v.offsetLeft + v.width, bottom: v.offsetTop + v.height } : { left: 0, top: 0, right: innerWidth, bottom: innerHeight };
  for (let n = from.parentElement; n; n = n.parentElement) {
    if (getComputedStyle(n).overflow === 'visible') continue;
    const r = n.getBoundingClientRect();
    const left = r.left + n.clientLeft;
    const top = r.top + n.clientTop;
    box = clip(box, { left, top, right: left + n.clientWidth, bottom: top + n.clientHeight });
  }
  return box;
}

/** Two boxes' overlap (none: zero-sized where `a` is). */
export function clip(a: ViewBox, b: ViewBox): ViewBox {
  const left = Math.max(a.left, b.left);
  const top = Math.max(a.top, b.top);
  return { left, top, right: Math.max(left, Math.min(a.right, b.right)), bottom: Math.max(top, Math.min(a.bottom, b.bottom)) };
}
