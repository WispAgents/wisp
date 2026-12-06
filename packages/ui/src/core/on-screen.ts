// Moving only where it's seen (R2-06): a crew avatar's spirit breathes and blinks forever (crew.css, home.css), and a
// long list of them (the Done group's check-ins) kept ~30 infinite animations running on rows scrolled away, ~130% CPU
// on an idle phone. Each spirit is watched by one shared IntersectionObserver: off screen, or with the page hidden (the
// app behind, another tab), its animations are paused where they are; back on screen they go on from there, so what's
// seen looks the same. Paused through the Web Animations API, with no CSS of its own (the first screen's CSS budget).
// prefers-reduced-motion stays the stylesheets' (no animation at all).

interface Watch {
  readonly els: Set<Element>;
  readonly seen: WeakMap<Element, boolean>;
  readonly io: IntersectionObserver;
}

const watches = new WeakMap<Document, Watch>();

function hidden(doc: Document): boolean {
  return doc.visibilityState === 'hidden';
}

/** Pauses or plays `el`'s own and its parts' animations: running only while it's on screen and the page is shown. */
export function applyOnScreen(el: Element, seen: boolean, doc: Document = el.ownerDocument): void {
  if (typeof el.getAnimations !== 'function') return;
  const run = seen && !hidden(doc);
  for (const a of el.getAnimations({ subtree: true })) {
    if (run && a.playState === 'paused') a.play();
    else if (!run && a.playState === 'running') a.pause();
  }
}

function watchOf(doc: Document): Watch | undefined {
  const known = watches.get(doc);
  if (known) return known;
  const IO = doc.defaultView?.IntersectionObserver;
  if (!IO) return undefined;
  const els = new Set<Element>();
  const seen = new WeakMap<Element, boolean>();
  const io = new IO((entries) => {
    for (const e of entries) {
      seen.set(e.target, e.isIntersecting);
      applyOnScreen(e.target, e.isIntersecting, doc);
    }
  });
  doc.addEventListener('visibilitychange', () => {
    for (const el of els) applyOnScreen(el, seen.get(el) === true, doc);
  });
  const w = { els, seen, io };
  watches.set(doc, w);
  return w;
}

/** Runs `el`'s animations only while it's on screen and the page is shown. Returns the stop (call it on cleanup). */
export function animateOnScreen(el: Element): () => void {
  const w = watchOf(el.ownerDocument);
  if (!w) return () => undefined;
  w.els.add(el);
  w.io.observe(el);
  return () => {
    w.els.delete(el);
    w.io.unobserve(el);
  };
}

/** Its animations changed (a new mood starts new ones): they follow what's known of it at once, not at its next
 *  crossing (a spirit that changed mood off screen would run again). */
export function refreshOnScreen(el: Element): void {
  const w = watches.get(el.ownerDocument);
  if (!w?.els.has(el)) return;
  const seen = w.seen.get(el);
  if (seen !== undefined) applyOnScreen(el, seen);
}
