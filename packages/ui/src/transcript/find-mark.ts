// The marks Find puts on what it found (R4-3): every place the words read in `root`, and the hit it is on, as CSS
// Custom Highlights (`wisp-find`, `wisp-find-current`, find.css). Ranges over the text as drawn, so nothing in the
// page is rewritten and Solid's nodes stay its own. A browser without the API rings the hit's step (`data-find-hit`).

const HL = (): boolean => typeof CSS !== 'undefined' && 'highlights' in CSS && typeof Highlight !== 'undefined';

/** Ranges over each case-insensitive occurrence of `query` in `root`'s text, node by node. */
export function findRanges(root: Node, query: string): Range[] {
  const q = query.toLowerCase();
  if (!q) return [];
  const out: Range[] = [];
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const text = (n.nodeValue ?? '').toLowerCase();
    for (let at = text.indexOf(q); at >= 0; at = text.indexOf(q, at + q.length)) {
      const r = document.createRange();
      r.setStart(n, at);
      r.setEnd(n, at + q.length);
      out.push(r);
    }
  }
  return out;
}

/** Brings a hit into sight: inside the output box that scrolls at 340px first (QA r2: the counter moved, the box
 *  didn't), then the page to the hit. */
function bringIn(hit: Range): void {
  const el = hit.startContainer.parentElement;
  const box = el?.closest<HTMLElement>('[data-kit="timeline-out"]');
  if (box && box.scrollHeight > box.clientHeight) {
    const r = hit.getBoundingClientRect();
    const b = box.getBoundingClientRect();
    box.scrollTop += r.top - b.top - box.clientHeight / 2;
  }
  // then the page, to the match itself: a box grown to its whole output (Show all) is taller than the screen, so
  // bringing the box in left a hit at line 1234 below it (QA r3)
  const page = scroller(box ?? el);
  if (page) {
    const r = hit.getBoundingClientRect();
    const p = page.getBoundingClientRect();
    if (r.top < p.top || r.bottom > p.bottom) page.scrollTop += r.top - p.top - page.clientHeight / 2;
  } else {
    const r = hit.getBoundingClientRect();
    if (r.top < 0 || r.bottom > innerHeight) scrollBy(0, r.top - innerHeight / 2);
  }
}

/** The nearest ancestor that scrolls vertically. */
function scroller(from: Element | null | undefined): HTMLElement | undefined {
  for (let e = from?.parentElement; e; e = e.parentElement) {
    const y = getComputedStyle(e).overflowY;
    if ((y === 'auto' || y === 'scroll') && e.scrollHeight > e.clientHeight) return e;
  }
  return undefined;
}

/** Marks `query` across `scope` and, brighter, inside `current` (the hit's step): only its `nth` occurrence when given
 *  (one hit per occurrence, QA #11), brought into sight. Returns what takes the marks off. */
export function markFind(scope: Element, current: Element | undefined, query: string, nth?: number): () => void {
  if (HL()) {
    const inside = current ? findRanges(current, query) : [];
    const one = nth === undefined ? undefined : inside[Math.min(nth, inside.length - 1)];
    const mine = one ? [one] : inside;
    const rest = findRanges(scope, query).filter((r) => !mine.includes(r) && !(one === undefined && current?.contains(r.startContainer)));
    if (one) bringIn(one);
    CSS.highlights.set('wisp-find', new Highlight(...rest));
    CSS.highlights.set('wisp-find-current', new Highlight(...mine));
    return () => {
      CSS.highlights.delete('wisp-find');
      CSS.highlights.delete('wisp-find-current');
    };
  }
  current?.setAttribute('data-find-hit', '');
  return () => current?.removeAttribute('data-find-hit');
}
