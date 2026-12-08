// Where the task's page holds the reader while it changes under them (v1 tail.js, turns.js renderBody): pictures growing,
// the reply box growing, a turn landing, streaming output. Every read comes before the one write in a frame.
import { atTail, dockShift, mediaShift, turnsShift, type Grew } from './media-shift.ts';
import { awayFromEnd, END_PX, follow, FOLLOWING, NUDGE_PX, PAUSED, type FollowEvent, type FollowState } from './follow.ts';

const PENDING = Symbol('pending');
const UP_KEYS = new Set(['PageUp', 'Home', 'ArrowUp']);
const DOWN_KEYS = new Set(['PageDown', 'ArrowDown']);

const editable = (t: EventTarget | null): boolean => t instanceof HTMLElement && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName));
const maxOf = (el: HTMLElement): number => Math.max(0, el.scrollHeight - el.clientHeight);
const distOf = (el: HTMLElement): number => Math.max(0, maxOf(el) - el.scrollTop);
const barOf = (body: HTMLElement): number => body.querySelector<HTMLElement>('[data-kit="it-bar"]')?.offsetHeight ?? 0;

/** A wheel or touch inside a nested scroller (a code block, a step's output, the reply textarea) moves that box when it
 *  still has travel in `dir` or isolates overscroll — it never chains to the task page. */
function nestedCanScroll(target: EventTarget | null, body: HTMLElement, dir: 'up' | 'down'): boolean {
  for (let el = target instanceof Element ? target : null; el && el !== body; el = el.parentElement) {
    if (el.scrollHeight <= el.clientHeight + 1) continue;
    const cs = getComputedStyle(el);
    if (!/(auto|scroll)/.test(cs.overflowY)) continue;
    if (cs.overscrollBehaviorY === 'contain' || cs.overscrollBehaviorY === 'none') return true;
    if (dir === 'up' && el.scrollTop > 0) return true;
    if (dir === 'down' && el.scrollTop + el.clientHeight < el.scrollHeight - 1) return true;
  }
  return false;
}

/** The control a click or key inside the turns pressed; plain text (focusing the window, clearing a selection) is none. */
function controlIn(target: EventTarget | null, root: HTMLElement): Element | undefined {
  if (!(target instanceof Element) || !root.contains(target)) return undefined;
  const hit = target.closest('button, summary, [role="button"], [aria-expanded], details');
  return hit !== null && root.contains(hit) ? hit : undefined;
}

/** A control the reader pressed, as it was then: whether it opened something shows in what it did since. */
interface Pressed {
  readonly el: Element;
  readonly expanded: string | null;
  readonly open: boolean | undefined;
  /** it went busy (Show all fetching the whole output, a stub's Open turn): what it opens comes when that ends */
  busy: boolean;
}
const pressedOf = (el: Element): Pressed => ({ el, expanded: el.getAttribute('aria-expanded'), open: el.closest('details')?.open, busy: false });
/** A fold opened by hand: the control flipped its aria-expanded or its details, went busy, or gave way to what it
 *  opened (Show N earlier turns). Copy, a rating or a link changes none of these, so the page keeps following. */
const acted = (p: Pressed): boolean =>
  p.busy || !p.el.isConnected || p.el.getAttribute('aria-expanded') !== p.expanded || p.el.closest('details')?.open !== p.open;

export interface Held {
  readonly stop: () => void;
  /** Pin to the bottom at once and follow from here (Jump to latest, follow-up, initial Chat landing). */
  readonly toEnd: () => void;
  /** Place the view at `top` without fighting follow state (kept place restore, Jump to top). */
  readonly place: (top: number, shouldFollow?: boolean) => void;
  /** Whether the view is currently following the end. */
  readonly following: () => boolean;
}

interface InputBindings {
  readonly isFollowing: () => boolean;
  readonly onUp: () => void;
  readonly onEnd: () => void;
  readonly onScroll: () => void;
  readonly onScrollbar: (dragging: boolean) => void;
}

function bindScrollInputs(body: HTMLElement, turnsEl: HTMLElement | null, b: InputBindings): () => void {
  let touchY: number | undefined;
  let draggingBar = false;
  const onWheel = (e: WheelEvent): void => {
    if (e.ctrlKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    if (e.deltaY < 0) {
      if (body.scrollTop > 0 && !nestedCanScroll(e.target, body, 'up')) b.onUp();
    } else if (e.deltaY > 0 && !b.isFollowing() && distOf(body) <= END_PX && !nestedCanScroll(e.target, body, 'down')) {
      b.onEnd();
    }
  };
  const onTouchStart = (e: TouchEvent): void => {
    touchY = e.touches.length === 1 ? e.touches[0]?.clientY : undefined;
  };
  const onTouchMove = (e: TouchEvent): void => {
    const t = e.touches[0];
    if (touchY === undefined || e.touches.length !== 1 || !t) return void (touchY = undefined);
    const dy = t.clientY - touchY;
    touchY = t.clientY;
    // dragging finger down scrolls content up toward older output; dragging finger up scrolls down toward latest
    if (dy > 2 && body.scrollTop > 0 && !nestedCanScroll(e.target, body, 'up')) b.onUp();
    else if (dy < -2 && !b.isFollowing() && distOf(body) <= END_PX && !nestedCanScroll(e.target, body, 'down')) b.onEnd();
  };
  const onTouchEnd = (): void => {
    touchY = undefined;
  };
  const onPointerDown = (e: PointerEvent): void => {
    if (e.target !== body || e.pointerType === 'touch') return;
    const r = body.getBoundingClientRect();
    if (e.clientX >= r.left + body.clientWidth || e.clientX <= r.left + body.clientLeft) {
      draggingBar = true;
      b.onScrollbar(true);
    }
  };
  const onPointerUp = (): void => {
    if (!draggingBar) return;
    draggingBar = false;
    b.onScrollbar(false);
  };
  const onKey = (e: KeyboardEvent): void => {
    if (e.altKey || e.metaKey || e.ctrlKey || e.isComposing || editable(e.target) || !body.isConnected) return;
    const t = e.target;
    if (t !== document.body && t !== document.documentElement && !(t instanceof Node && body.contains(t))) return;
    if (UP_KEYS.has(e.key) || (e.key === ' ' && e.shiftKey)) {
      if (body.scrollTop > 0) b.onUp();
    } else if (e.key === 'End') {
      b.onEnd();
    } else if ((DOWN_KEYS.has(e.key) || (e.key === ' ' && !e.shiftKey)) && !b.isFollowing() && distOf(body) <= END_PX) {
      b.onEnd();
    }
  };
  // selecting words while output streams under them: the page stops moving them away (opencode)
  const onSelect = (): void => {
    if (!b.isFollowing() || !turnsEl?.querySelector('[data-live]')) return;
    const sel = document.getSelection();
    if (sel && !sel.isCollapsed && sel.anchorNode && turnsEl.contains(sel.anchorNode)) b.onUp();
  };
  body.addEventListener('scroll', b.onScroll, { passive: true });
  body.addEventListener('wheel', onWheel, { passive: true });
  body.addEventListener('touchstart', onTouchStart, { passive: true });
  body.addEventListener('touchmove', onTouchMove, { passive: true });
  body.addEventListener('touchend', onTouchEnd, { passive: true });
  body.addEventListener('touchcancel', onTouchEnd, { passive: true });
  body.addEventListener('pointerdown', onPointerDown, { passive: true });
  window.addEventListener('pointerup', onPointerUp, { passive: true });
  window.addEventListener('pointercancel', onPointerUp, { passive: true });
  document.addEventListener('keydown', onKey, { capture: true });
  document.addEventListener('selectionchange', onSelect);
  return () => {
    body.removeEventListener('scroll', b.onScroll);
    body.removeEventListener('wheel', onWheel);
    body.removeEventListener('touchstart', onTouchStart);
    body.removeEventListener('touchmove', onTouchMove);
    body.removeEventListener('touchend', onTouchEnd);
    body.removeEventListener('touchcancel', onTouchEnd);
    body.removeEventListener('pointerdown', onPointerDown);
    window.removeEventListener('pointerup', onPointerUp);
    window.removeEventListener('pointercancel', onPointerUp);
    document.removeEventListener('keydown', onKey, { capture: true });
    document.removeEventListener('selectionchange', onSelect);
  };
}

/** Pictures, dock, viewport and turns watched by one ResizeObserver: every read comes before the one write in a frame. */
export function holdMedia(body: HTMLElement, dock: HTMLElement, away?: (o: { readonly away: boolean; readonly fresh: boolean }) => void): Held {
  const anchors = typeof CSS !== 'undefined' && CSS.supports?.('overflow-anchor', 'auto') === true;
  const sizes = new WeakMap<Element, number | null | typeof PENDING>();
  const size = (m: Element): number | null => (m.getClientRects().length > 0 ? (m as HTMLElement).offsetHeight : null);
  const turnsEl = body.querySelector<HTMLElement>(':scope > [data-kit="turns"]');
  const barEl = body.querySelector<HTMLElement>(':scope > [data-kit="it-bar"]');
  let state: FollowState = atTail(body) ? { ...FOLLOWING, max: maxOf(body) } : { ...PAUSED, max: maxOf(body) };
  const turns = turnsEl ? turnFollower(body, turnsEl, anchors, dock, () => state.following) : undefined;
  let tail = atTail(body);
  let scrollbarDrag = false;
  let lastTop = body.scrollTop;
  let shown = { away: false, fresh: false };
  const tell = (grewAway: boolean): void => {
    const isAway = awayFromEnd(state, body);
    const next = { away: isAway, fresh: isAway && (shown.fresh || grewAway) };
    if (next.away !== shown.away || next.fresh !== shown.fresh) away?.((shown = next));
  };
  const set = (e: FollowEvent): void => {
    const was = state.following;
    state = follow(state, e);
    if (state.following !== was) body.toggleAttribute('data-following', state.following);
  };
  body.toggleAttribute('data-following', state.following);
  // keep `turns`'s height in `held` current after our own writes so aResizeObserver firing in the next frame after an
  // initial mount, place(), or toEnd() doesn't mistake already-rendered turns for a fresh growth delta
  const syncHeldTurns = (): void => {
    if (turnsEl) held.set(turnsEl, turnsEl.offsetHeight);
  };
  const pin = (): void => {
    const before = body.scrollTop;
    const sh = body.scrollHeight;
    body.scrollTop = sh;
    const top = body.scrollTop;
    const max = Math.max(0, sh - body.clientHeight);
    lastTop = top;
    // read turnsEl height BEFORE set() mutates data-following so we never force a second synchronous style+layout
    syncHeldTurns();
    if (Math.abs(top - before) >= 0.5) set({ type: 'pinned', top, max });
    else set({ type: 'end', max });
  };
  const toEnd = (): void => {
    turns?.armNow();
    turns?.clearHand();
    turns?.stayEnd();
    const before = body.scrollTop;
    const sh = body.scrollHeight;
    body.scrollTop = sh;
    const top = body.scrollTop;
    const ch = body.clientHeight;
    const max = Math.max(0, sh - ch);
    lastTop = top;
    syncHeldTurns();
    tail = atTail({ scrollHeight: sh, scrollTop: top, clientHeight: ch });
    turns?.onScroll();
    if (Math.abs(top - before) >= 0.5) set({ type: 'end', top, max });
    else set({ type: 'end', max });
    tell(false);
  };
  const place = (target: number, shouldFollow = false): void => {
    turns?.armNow();
    turns?.clearHand();
    const before = body.scrollTop;
    body.scrollTop = target;
    const actual = body.scrollTop;
    const sh = body.scrollHeight;
    const ch = body.clientHeight;
    const max = Math.max(0, sh - ch);
    lastTop = actual;
    syncHeldTurns();
    tail = atTail({ scrollHeight: sh, scrollTop: actual, clientHeight: ch });
    turns?.onScroll();
    set(
      shouldFollow
        ? Math.abs(actual - before) >= 0.5
          ? { type: 'end', top: actual, max }
          : { type: 'end', max }
        : { type: 'pause', max },
    );
    tell(false);
  };
  const held = new Map<Element, number>();
  const ro = new ResizeObserver((entries) => {
    const grew: Grew[] = [];
    const by = { dock: 0, view: 0, turns: 0, bar: 0 };
    for (const { target: m, borderBoxSize } of entries) {
      if (m === dock || m === body || m === turnsEl || m === barEl) {
        const to = borderBoxSize[0]?.blockSize ?? (m as HTMLElement).offsetHeight;
        const from = held.get(m);
        held.set(m, to);
        if (from !== undefined) by[m === dock ? 'dock' : m === body ? 'view' : m === turnsEl ? 'turns' : 'bar'] = to - from;
        continue;
      }
      if (!m.isConnected) {
        ro.unobserve(m);
        continue;
      }
      const from = sizes.get(m);
      const to = size(m);
      sizes.set(m, to);
      if (from !== PENDING && from != null && to != null && Math.abs(to - from) >= 1) grew.push({ top: m.getBoundingClientRect().top, from, to });
    }
    if (!body.isConnected || body.clientHeight === 0) return;
    if (turns?.byHand()) {
      // reader expanded a fold by hand: never yank past it; if the end moved out of view, pause so streaming stays put
      if (state.following && distOf(body) > END_PX) set({ type: 'pause', max: maxOf(body) });
      tell(false);
      return void (tail = atTail(body));
    }
    if (state.following && !scrollbarDrag) {
      // even before turnFollower's initial rAF arming finishes, any growth while following must pin the end immediately
      if (turns?.armed() !== true) turns?.armNow();
      if (grew.length === 0 && Math.abs(by.turns) >= 1 && turns?.grew(by.turns)) {
        const top = body.scrollTop;
        const max = maxOf(body);
        lastTop = top;
        if (atTail(body)) set({ type: 'pinned', top, max });
        else {
          set({ type: 'pause', max });
          tell(false);
        }
        return void (tail = atTail(body));
      }
      if (distOf(body) > 0.5) {
        pin();
        return void (tail = atTail(body));
      }
    }
    if (grew.length === 0 && Math.abs(by.turns) >= 1 && turns?.grew(by.turns)) {
      lastTop = body.scrollTop;
    }
    if (by.turns >= 1 && !state.following) tell(true);
    const dockEnd = (by.dock !== 0 || by.view !== 0) && dockShift({ scrollHeight: body.scrollHeight, scrollTop: body.scrollTop, clientHeight: body.clientHeight, dock: by.dock, view: by.view }) === 'end';
    if (grew.length === 0 && !dockEnd) return;
    const dy = grew.length === 0 ? 0 : mediaShift({ tail: state.following || (tail && body.scrollTop > 0), anchors, inset: body.getBoundingClientRect().top + barOf(body), grew });
    if (dy === 'end' || dockEnd) pin();
    else if (Math.abs(dy) >= 1) {
      body.scrollTop += dy;
      lastTop = body.scrollTop;
    }
    tail = atTail(body);
  });
  const watchEl = (m: Element): void => {
    if (sizes.has(m)) return;
    sizes.set(m, PENDING);
    ro.observe(m);
  };
  const watch = (root: ParentNode): void => {
    for (const m of root.querySelectorAll('img, video')) watchEl(m);
  };
  watch(body);
  ro.observe(dock);
  ro.observe(body);
  if (turnsEl) ro.observe(turnsEl);
  if (barEl) ro.observe(barEl);
  const mo = new MutationObserver((records) => {
    // inspect only newly added DOM nodes instead of scanning the entire task body with querySelectorAll on every mutation
    for (const rec of records) {
      if (rec.type !== 'childList' || rec.addedNodes.length === 0) continue;
      for (const n of rec.addedNodes) {
        if (!(n instanceof Element)) continue;
        if (n.tagName === 'IMG' || n.tagName === 'VIDEO') watchEl(n);
        else if (n.childElementCount > 0) watch(n);
      }
    }
    turns?.changed(records);
  });
  mo.observe(body, { childList: true, subtree: true, attributes: true, attributeFilter: ['data-live', 'aria-busy'] });
  const unbind = bindScrollInputs(body, turnsEl, {
    isFollowing: () => state.following,
    onUp: () => {
      set({ type: 'up' });
      tell(false);
    },
    onEnd: toEnd,
    onScroll: () => {
      const top = body.scrollTop;
      // following, and the page moved up with nothing of the reader's behind it (wheel, touch and keys pause through
      // onUp before their scroll lands; the scrollbar and a fold opened by hand are theirs): the browser clamped the
      // view while the page shrank and grew again before this event (a follow-up interrupting a run: that turn folds
      // as the next one lands). That isn't the reader leaving the end, so the end it stays.
      if (state.following && !scrollbarDrag && !turns?.byHand() && top < lastTop - NUDGE_PX && distOf(body) > 1) {
        pin();
        tail = atTail(body);
        turns?.onScroll();
        return void tell(false);
      }
      set({ type: 'scroll', top, max: maxOf(body), moved: top - lastTop });
      lastTop = top;
      tail = atTail(body);
      turns?.onScroll();
      tell(false);
    },
    onScrollbar: (dragging) => {
      scrollbarDrag = dragging;
      if (!dragging && state.following && distOf(body) > 0.5) pin();
    },
  });
  return {
    stop: () => {
      turns?.stop();
      ro.disconnect();
      mo.disconnect();
      unbind();
    },
    toEnd,
    place,
    following: () => state.following,
  };
}

/** F-page-44 (v1 turns.js renderBody `follow` / `place` / `land`): a turn landing while you read doesn't move you; at
 *  the end Cards mode takes you to its start, while Chat mode keeps pinning the end. Not while the task opens (its
 *  initial placement is the frame's), and not for a fold the reader opened themselves (`byHand`). */
export function turnFollower(
  body: HTMLElement,
  turnsEl: HTMLElement,
  anchors: boolean,
  dock?: HTMLElement,
  following?: () => boolean,
): {
  onScroll: () => void;
  changed: (r: readonly MutationRecord[]) => void;
  grew: (by: number) => boolean;
  armed: () => boolean;
  armNow: () => void;
  byHand: () => boolean;
  clearHand: () => void;
  /** the reader asked for the end (a follow-up sent, Jump to latest, End): the turns on the page now never land */
  stayEnd: () => void;
  stop: () => void;
} {
  let armed = false;
  let frame: number | undefined;
  let landed: HTMLElement | undefined;
  let fresh = false;
  let atEnd = atTail(body);
  let reading: { el: HTMLElement; top: number } | undefined;
  // turns that were there when the reader asked for the end: one finishing later (the run a follow-up interrupted)
  // isn't a fresh landing, so the view stays at the end rather than jumping back to that turn's start
  let before = new Set<string>();
  const all = (): HTMLElement[] => [...turnsEl.querySelectorAll<HTMLElement>('[data-turn]')];
  const readLine = (): void => {
    if (anchors) return;
    const top = body.getBoundingClientRect().top;
    const el = all().find((t) => t.getBoundingClientRect().bottom > top + 1);
    reading = el ? { el, top: el.getBoundingClientRect().top - top } : undefined;
  };
  const arm = (): void => {
    if (armed || frame !== undefined || !turnsEl.querySelector('[data-turn]')) return;
    frame = requestAnimationFrame(() => {
      frame = undefined;
      armed = true;
      readLine();
    });
  };
  // the control last pressed in the turns: what it opens lands within two frames (`fresh`) of the press, or of the
  // end of its busy state (Show all's output comes from the server long after the press)
  let pressed: Pressed | undefined;
  let clear: number | undefined;
  const clearHand = (): void => {
    if (clear !== undefined) cancelAnimationFrame(clear);
    clear = undefined;
    fresh = false;
    pressed = undefined;
  };
  const freshen = (): void => {
    fresh = true;
    if (clear !== undefined) cancelAnimationFrame(clear);
    clear = requestAnimationFrame(() => {
      clear = requestAnimationFrame(() => {
        clear = undefined;
        fresh = false;
      });
    });
  };
  const hand = (e: Event): void => {
    const el = controlIn(e.target, turnsEl);
    if (!el) return;
    pressed = pressedOf(el);
    freshen();
  };
  const isBusy = (el: Element): boolean => el.getAttribute('aria-busy') === 'true';
  const handNow = (): boolean => {
    const p = pressed;
    if (!p) return false;
    if (isBusy(p.el)) p.busy = true;
    return (fresh || isBusy(p.el)) && acted(p);
  };
  body.addEventListener('click', hand, { capture: true, passive: true });
  body.addEventListener('keydown', hand, { capture: true });
  arm();
  return {
    onScroll: () => {
      atEnd = atTail(body);
      if (armed) readLine();
    },
    changed: (records) => {
      // the pressed control went busy, or stopped: what it opened lands now, so the two frames start again
      const p = pressed;
      if (p && records.some((r) => r.type === 'attributes' && r.target === p.el && r.attributeName === 'aria-busy')) {
        if (isBusy(p.el)) p.busy = true;
        else if (p.busy) freshen();
      }
      arm();
      if (!armed) return;
      const turns = all();
      const last = turns[turns.length - 1];
      if (!last) return;
      for (const r of records) {
        if (r.type === 'childList' && [...r.addedNodes].some((n) => n === last || (n instanceof HTMLElement && n.contains(last)))) landed = last;
        if (r.type === 'attributes' && r.target === last && !last.hasAttribute('data-live')) landed = last;
      }
      if (landed && before.has(landed.dataset['turn'] ?? '')) landed = undefined;
    },
    grew: (by) => {
      if (!armed || handNow() || (by < 0 && !landed)) {
        landed = undefined;
        return false;
      }
      const top = body.getBoundingClientRect().top;
      const tail = following ? following() : by > 0 ? atTail({ scrollHeight: body.scrollHeight - by, scrollTop: body.scrollTop, clientHeight: body.clientHeight }) : atEnd;
      const was = reading?.el.isConnected ? reading : undefined;
      const to = landed?.isConnected ? landed : undefined;
      landed = undefined;
      const chat = body.hasAttribute('data-chat');
      const room = chat ? body.clientHeight - barOf(body) - (dock?.offsetHeight ?? 0) : 0;
      const d = turnsShift({ tail, anchors, landed: !!to, chat, grew: by, room, ...(was && { held: { from: was.top, to: was.el.getBoundingClientRect().top - top } }) });
      if (d === 'land' && to) body.scrollTop += to.getBoundingClientRect().top - top - barOf(body);
      else if (d === 'end') body.scrollTop = body.scrollHeight;
      else if (typeof d === 'number' && Math.abs(d) >= 1) body.scrollTop += d;
      else return false;
      atEnd = atTail(body);
      readLine();
      return true;
    },
    armed: () => armed,
    armNow: () => {
      if (frame !== undefined) cancelAnimationFrame(frame);
      frame = undefined;
      armed = true;
      readLine();
    },
    byHand: handNow,
    clearHand,
    stayEnd: () => {
      before = new Set(all().map((t) => t.dataset['turn'] ?? ''));
    },
    stop: () => {
      if (frame !== undefined) cancelAnimationFrame(frame);
      if (clear !== undefined) cancelAnimationFrame(clear);
      body.removeEventListener('click', hand, { capture: true });
      body.removeEventListener('keydown', hand, { capture: true });
    },
  };
}
