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

/** The text box's CSS that decides where its text wraps, copied onto the measuring copy. */
const MIRRORED = [
  'boxSizing', 'width', 'borderTopWidth', 'borderRightWidth', 'borderBottomWidth', 'borderLeftWidth',
  'paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft', 'fontFamily', 'fontSize', 'fontWeight', 'fontStyle',
  'fontVariant', 'fontStretch', 'letterSpacing', 'wordSpacing', 'lineHeight', 'textTransform', 'textIndent', 'tabSize',
  'whiteSpace', 'wordBreak', 'overflowWrap',
] as const;

/** Where the caret of a text box is: an invisible copy of the box with the text up to the caret, then a mark. Read only
 * while a menu is open (one layout per keystroke there, none elsewhere). */
export function caretBox(box: HTMLTextAreaElement, at: number): CaretBox {
  const css = getComputedStyle(box);
  const copy = document.createElement('div');
  for (const k of MIRRORED) copy.style[k] = css[k];
  copy.style.position = 'absolute';
  copy.style.visibility = 'hidden';
  copy.style.top = '0';
  copy.style.left = '-9999px';
  copy.style.overflow = 'hidden';
  copy.style.whiteSpace = 'pre-wrap';
  copy.textContent = box.value.slice(0, at);
  const mark = document.createElement('span');
  mark.textContent = '\u200b';
  copy.append(mark);
  document.body.append(copy);
  const r = box.getBoundingClientRect();
  // offsets count from inside the copy's border; the box's rect from outside its own
  const x = r.left + box.clientLeft + mark.offsetLeft - box.scrollLeft;
  const top = r.top + box.clientTop + mark.offsetTop - box.scrollTop;
  const lh = mark.offsetHeight || Number.parseFloat(css.lineHeight) || Number.parseFloat(css.fontSize) * 1.4;
  copy.remove();
  // a caret scrolled out of the box stays at the box's edge
  const clampY = (y: number): number => Math.max(r.top, Math.min(y, r.bottom));
  return { x: Math.min(x, r.right), top: clampY(top), bottom: clampY(top + lh) };
}

/** What the user can see of a menu inside `from`: the visual viewport (a phone's keyboard and pinch zoom shrink it),
 * cut by every ancestor that clips (a scrolling task body clips the reply box's menu at its top), in page coordinates. */
export function seenBox(from: Element): ViewBox {
  const v = window.visualViewport;
  let box: ViewBox = v ? { left: v.offsetLeft, top: v.offsetTop, right: v.offsetLeft + v.width, bottom: v.offsetTop + v.height } : { left: 0, top: 0, right: window.innerWidth, bottom: window.innerHeight };
  for (let n = from.parentElement; n && n !== document.body; n = n.parentElement) {
    const css = getComputedStyle(n);
    if (css.overflowX === 'visible' && css.overflowY === 'visible') continue;
    const r = n.getBoundingClientRect();
    box = clip(box, { left: r.left + n.clientLeft, top: r.top + n.clientTop, right: r.left + n.clientLeft + n.clientWidth, bottom: r.top + n.clientTop + n.clientHeight });
  }
  return box;
}

/** Two boxes' overlap (an empty one stays where `a` is, zero-sized). */
export function clip(a: ViewBox, b: ViewBox): ViewBox {
  const left = Math.max(a.left, b.left);
  const top = Math.max(a.top, b.top);
  return { left, top, right: Math.max(left, Math.min(a.right, b.right)), bottom: Math.max(top, Math.min(a.bottom, b.bottom)) };
}
