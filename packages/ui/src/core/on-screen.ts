// Moving only where it's seen (R2-06): a crew avatar's spirit breathes and blinks forever (crew.css, home.css), and a
// long list of them (the Done group's check-ins) kept ~30 infinite animations running on rows scrolled away, ~130% CPU
// on an idle phone. Each spirit is watched by one shared IntersectionObserver: off screen, or with the page hidden (the
// app behind, another tab), its animations are paused where they are; back on screen they go on from there, so what's
// seen looks the same. Paused through the Web Animations API, with no CSS of its own (the first screen's CSS budget).
// prefers-reduced-motion stays the stylesheets' (no animation at all).
// The blink is no endless keyframe either (each one repainted the face every frame, ~1.1k CPU ticks per 10 s for three
// avatars on screen): one timer for the page sets data-blink on a spirit that's on screen every 3.5–7 s, at its own
// moment, for the 0.24 s the stylesheets' blink takes (crew.css, home.css).

interface Watch {
  readonly els: Set<Element>;
  readonly seen: WeakMap<Element, boolean>;
  readonly io: IntersectionObserver;
  /** when each spirit blinks next (ms, the page's clock) */
  readonly next: WeakMap<Element, number>;
  stopTick?: (() => void) | undefined;
}

/** how often the blink timer looks; a spirit blinks every BLINK_MS[0]–BLINK_MS[1] */
export const BLINK_TICK_MS = 1_000;
export const BLINK_MS: readonly [number, number] = [3_500, 7_000];
/** as long as the stylesheets' blink (0.24 s), and a frame */
export const BLINK_HOLD_MS = 260;

/** One look of the blink timer: each spirit on screen whose moment came blinks, and gets its next moment. */
export function blinkTick(els: Iterable<Element>, seen: (el: Element) => boolean, next: WeakMap<Element, number>, now: number, random: () => number = Math.random): Element[] {
  const blinking: Element[] = [];
  for (const el of els) {
    const at = next.get(el);
    const after = (): number => now + BLINK_MS[0] + random() * (BLINK_MS[1] - BLINK_MS[0]);
    if (at === undefined) {
      next.set(el, now + random() * BLINK_MS[1]); // they don't all blink together
      continue;
    }
    if (now < at) continue;
    next.set(el, after());
    if (seen(el)) blinking.push(el);
  }
  return blinking;
}

function startBlinks(w: Watch, doc: Document): void {
  const win = doc.defaultView;
  if (w.stopTick || !win) return;
  const id = win.setInterval(() => {
    if (hidden(doc)) return;
    const now = win.performance.now();
    for (const el of blinkTick(w.els, (e) => w.seen.get(e) === true, w.next, now)) {
      el.setAttribute('data-blink', '');
      win.setTimeout(() => el.removeAttribute('data-blink'), BLINK_HOLD_MS);
    }
  }, BLINK_TICK_MS);
  w.stopTick = () => win.clearInterval(id);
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
  const w: Watch = { els, seen, io, next: new WeakMap() };
  watches.set(doc, w);
  return w;
}

/** Runs `el`'s animations only while it's on screen and the page is shown. Returns the stop (call it on cleanup). */
export function animateOnScreen(el: Element): () => void {
  const w = watchOf(el.ownerDocument);
  if (!w) return () => undefined;
  w.els.add(el);
  w.io.observe(el);
  startBlinks(w, el.ownerDocument);
  return () => {
    w.els.delete(el);
    w.io.unobserve(el);
    if (w.els.size === 0) {
      w.stopTick?.(); // no spirit left: no timer
      w.stopTick = undefined;
    }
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
