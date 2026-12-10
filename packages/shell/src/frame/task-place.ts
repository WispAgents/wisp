// Where the open task's reader is (TaskView.tsx): each task keeps its place (v1 split.js keepPlace/backToPlace,
// F-task-17), read as the reader scrolls and written when it closes or the page hides, put back once on opening it;
// its Transcript view with it; the turns folded behind the ledger (ADR-0068) and the view sent to the end on a
// follow-up.
import { createEffect, createMemo, createSignal, onCleanup, untrack, type Accessor } from 'solid-js';
import type { Json, EntityKey } from '@wisp/client';
import { foldedFrom } from './rows-view.ts';
import { chatFold, stageAfter, stagedOf } from './chat-fold.ts';
import { keep, placeOf, placesLoaded, placesStore, scrollFor, type Place } from './place.ts';
import type { TaskScroll } from '@wisp/ui';
import type { useShell } from '../context.tsx';
import type { useChatSettings } from './chat-settings.ts';
import type { TurnRow } from './task-rows.ts';

type Shell = ReturnType<typeof useShell>;

/** What place keeping reads of the page: the task, its turns, and the body and scroll control its refs hold. */
export interface TaskPlaceCtx {
  readonly shell: Shell;
  readonly key: EntityKey;
  /** the page's own Back, when it has one */
  readonly onBack: (() => void) | undefined;
  readonly chat: ReturnType<typeof useChatSettings>;
  readonly built: Accessor<boolean>;
  readonly turns: () => readonly TurnRow[];
  readonly bodyEl: () => HTMLElement | undefined;
  readonly scrollCtrl: () => TaskScroll | undefined;
}

export function useTaskPlace(c: TaskPlaceCtx) {
  const { shell, key, chat, built, turns, bodyEl, scrollCtrl } = c;
let appliedPlace = false;
let userScrolledBeforePlace = false;
const places = placesStore(shell.client);
const turnTops = (el: HTMLElement): { id: string; top: number }[] => {
  const at = el.getBoundingClientRect().top - el.scrollTop;
  return [...el.querySelectorAll<HTMLElement>('[data-turn]')].map((t) => ({ id: t.dataset['turn'] ?? '', top: t.getBoundingClientRect().top - at }));
};
/** O(log T) binary search for the single turn at the top of the viewport (used on scroll frames by placeOf). */
const turnTopAtScroll = (el: HTMLElement): { id: string; top: number }[] => {
  const nodes = el.querySelectorAll<HTMLElement>('[data-turn]');
  const n = nodes.length;
  if (n === 0) return [];
  const scrollTop = el.scrollTop;
  const at = el.getBoundingClientRect().top - scrollTop;
  if (scrollTop < 1) {
    const first = nodes[0]!;
    return [{ id: first.dataset['turn'] ?? '', top: first.getBoundingClientRect().top - at }];
  }
  let lo = 0;
  let hi = n - 1;
  let best = -1;
  let bestTop = 0;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const top = nodes[mid]!.getBoundingClientRect().top - at;
    if (top <= scrollTop + 1) {
      best = mid;
      bestTop = top;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return best >= 0 ? [{ id: nodes[best]!.dataset['turn'] ?? '', top: bestTop }] : [];
};
// kept by the page's own Back just before it leaves: read while the layout is still the frame's (free), where the
// close's read came after the stage had flipped and forced a style and layout of the half-changed page (F-phone-8).
// Back also lets go of the focus first (it goes to the page, as when the button is removed): removing the focused
// button with the page forced another style recalc of the list coming back
let kept = false;
// the place is read as the reader scrolls (once a frame, while the layout is the frame's own), so keeping it on the
// way out reads nothing: read in the close it forced a layout of the half-changed page, 7.5 ms of a Mark done
// (the flicker gate's profile). Never scrolled since it opened: the kept place stands as it was.
let placeSeen: { place: Place | undefined } | undefined;
let reading = 0;
const currentPlace = (el: HTMLElement | undefined, isChat: boolean, tx: boolean): Place | undefined => {
  if (!el || !el.isConnected || el.checkVisibility?.() === false || !el.querySelector('[data-turn]')) {
    const prev = placeSeen?.place ?? (untrack(places.value) as unknown as Readonly<Record<string, Place>> | undefined)?.[key];
    if (!prev) return tx ? { end: isChat, dy: 0, top: 0, transcript: true } : undefined;
    if (tx) return { ...prev, transcript: true };
    const { transcript: _drop, ...rest } = prev;
    return rest.end || rest.turn !== undefined || rest.top > 0 ? rest : undefined;
  }
  return placeOf(el, turnTopAtScroll(el), { following: scrollCtrl()?.following() === true, chat: isChat, transcript: tx });
};
const notePlace = (el: HTMLElement, isChat: boolean): void => {
  if (reading) return;
  reading = requestAnimationFrame(() => {
    reading = 0;
    // a page already hidden (a phone's Back through history hides the main pane first) has no place to read: every
    // turn would measure 0 and the kept place would become the top
    if (!el.isConnected || el.checkVisibility?.() === false || !el.querySelector('[data-turn]')) return;
    placeSeen = { place: placeOf(el, turnTopAtScroll(el), { following: scrollCtrl()?.following() === true, chat: isChat, transcript: untrack(stepsShown) }) };
  });
};
onCleanup(() => cancelAnimationFrame(reading));
const keepPlace = (): void => {
  if (kept || !placeSeen) return;
  const p = placeSeen.place;
  places.set((cur) => keep(cur as unknown as Record<string, Place>, key, p) as unknown as Json);
};
onCleanup(keepPlace);
const back = c.onBack;
const leave =
  back &&
  ((): void => {
    keepPlace();
    kept = true;
    const focused = document.activeElement;
    if (focused instanceof HTMLElement && bodyEl()?.parentElement?.contains(focused)) focused.blur();
    back();
  });
const onHide = (): void => {
  if (document.visibilityState === 'hidden') keepPlace();
};
addEventListener('pagehide', keepPlace);
document.addEventListener('visibilitychange', onHide);
onCleanup(() => {
  removeEventListener('pagehide', keepPlace);
  document.removeEventListener('visibilitychange', onHide);
});
const initialPlace = (untrack(places.value) as unknown as Readonly<Record<string, Place>> | undefined)?.[key];
const [stepsOpen, setStepsOpen] = createSignal(initialPlace?.transcript === true);
let stepsTouched = false;
if (!placesLoaded(places)) {
  void places.ready.then(() => {
    if (stepsTouched) return;
    const saved = (untrack(places.value) as unknown as Readonly<Record<string, Place>> | undefined)?.[key];
    if (saved?.transcript !== undefined) setStepsOpen(saved.transcript);
  });
}
const setTaskTranscript = (next: boolean): void => {
  stepsTouched = true;
  const wasFollowing = scrollCtrl()?.following() === true;
  setStepsOpen(next);
  kept = false;
  if (wasFollowing && scrollCtrl()) scrollCtrl()?.toEnd();
  const p = currentPlace(bodyEl(), untrack(chat.chatMode), next);
  placeSeen = { place: p };
  places.set((cur) => keep(cur as unknown as Record<string, Place>, key, p) as unknown as Json);
};
const showStream = (): boolean => chat.chatMode() || stepsOpen();
const stepsShown = (): boolean => stepsOpen();
// the latest turn shows whole; the earlier ones are the ledger's (ADR-0068). Once the reader has left the end, the
// first turn shown whole stays whole as turns land (F-page-44): what they read doesn't fold into a row under them
const [keepFrom, setKeepFrom] = createSignal<string | undefined>(undefined);
// Chat mode is one conversation, never folded behind the ledger: its latest turns, the older ones behind Show N
// earlier turns (v1 VISIBLE_TURNS), so a long task lays out a few turns on opening, not every one it ever had
const [earlierShown, setEarlierShown] = createSignal(false);
// the shown turns are built from the latest back, one per task after the first frame (stagedOf): the page opens on its
// latest turn at once and is whole a few tasks later. Anything that measures or reaches the earlier ones (a kept place
// that isn't the end, Show earlier, a deep link, Find, the reader moving the page) builds the rest at once.
const [stage, setStage] = createSignal(1);
const wholeNow = (): void => void setStage(Number.POSITIVE_INFINITY);
const showEarlier = (): void => {
  wholeNow();
  setEarlierShown(true);
};
const fold0 = createMemo(() => (chat.chatMode() ? chatFold(turns(), keepFrom(), earlierShown()) : { ...foldedFrom(turns(), false, keepFrom(), 1), earlier: 0 }));
const fold = createMemo(() => {
  const f = fold0();
  const shown = stagedOf(f.shown, stage());
  return shown === f.shown ? f : { ...f, shown };
});
let staging = 0;
// once every shown turn is built the stage is whole for good: a count left behind would slice the earlier turns off
// the moment a follow-up (or the run's next turn) lands, leaving the page on that turn alone at its top until the
// reader moved it
const shownCount = createMemo(() => fold0().shown.length);
const stageNext = (): void => {
  staging = 0;
  const next = stageAfter(stage(), fold0().shown.length);
  if (next !== Number.POSITIVE_INFINITY) staging = window.setTimeout(stageNext, 0);
  setStage(next);
};
createEffect(() => {
  const n = shownCount();
  if (!built() || staging || n === 0 || stage() === Number.POSITIVE_INFINITY) return;
  if (stage() >= n) return wholeNow();
  // after the latest turn's frame paints
  requestAnimationFrame(() => (staging ||= window.setTimeout(stageNext, 0)));
});
onCleanup(() => clearTimeout(staging));
const keepShown = (el: HTMLElement): void => {
  if (keepFrom() === undefined && el.scrollHeight - el.scrollTop - el.clientHeight >= 2) setKeepFrom(fold().shown[0]?.id);
};
// a follow-up sent goes to the end: immediately re-engages hold-view's follow state (clearing any byHand fold flag)
// so the optimistic turn and streamed output stay pinned from the very first frame
const toEnd = (): void => {
  setKeepFrom(undefined);
  if (scrollCtrl()) {
    scrollCtrl()?.toEnd();
    requestAnimationFrame(() => {
      if (scrollCtrl()?.following()) scrollCtrl()?.toEnd();
    });
  } else {
    requestAnimationFrame(() => {
      const el = bodyEl();
      if (el) el.scrollTop = el.scrollHeight;
    });
  }
};
let placed = false;
createEffect(() => {
  if (placed || !built() || turns().length === 0) return;
  placed = true;
  const isChat = untrack(chat.chatMode);
  const apply = (): void => {
    appliedPlace = true;
    if (userScrolledBeforePlace) return;
    const el = bodyEl();
    if (!el || !el.isConnected) return;
    const p = (places.value() as unknown as Readonly<Record<string, Place>> | undefined)?.[key];
    // a place on a turn behind Show earlier (v1: the turn being read stays): every turn shown, then measured
    if (p?.turn !== undefined && isChat && !fold().shown.some((x) => x.id === p.turn) && turns().some((x) => x.id === p.turn)) showEarlier();
    let wentEnd = false;
    if (p && !(p.end || (isChat && p.turn === undefined && p.top <= 1))) wholeNow();
    if (p) {
      if (p.end || (isChat && p.turn === undefined && p.top <= 1)) {
        if (scrollCtrl()) scrollCtrl()?.toEnd();
        else el.scrollTop = el.scrollHeight;
        wentEnd = true;
      } else {
        const top = scrollFor(p, el, turnTops(el));
        if (scrollCtrl()) scrollCtrl()?.place(top, false);
        else el.scrollTop = top;
      }
    } else if (isChat) {
      // Chat mode with no saved reading position opens at the bottom, pinned & following
      if (scrollCtrl()) scrollCtrl()?.toEnd();
      else el.scrollTop = el.scrollHeight;
      wentEnd = true;
    } else {
      // Cards mode opens at top; follow if the whole page fits at the end
      scrollCtrl()?.place(el.scrollTop, el.scrollHeight - el.scrollTop - el.clientHeight <= 2);
    }
    const tx = untrack(stepsShown);
    // when pinned to end, skip turnTopAtScroll (querySelectorAll + getBoundingClientRect) and keepShown (forced layout):
    // scrollFor() only inspects `p.end` when end is true, and being at the end never triggers keepFrom
    if (wentEnd) {
      placeSeen = { place: { end: true, dy: 0, top: 0, ...(tx && { transcript: true as const }) } };
    } else {
      placeSeen = { place: placeOf(el, turnTopAtScroll(el), { following: scrollCtrl()?.following() === true, chat: isChat, transcript: tx }) };
      keepShown(el);
    }
  };
  // once places finished loading (every task switch after boot), place in a microtask before the turns' frame paints
  // so Chat mode lands at the bottom with zero flash of turn 1; on hard reload wait for persisted places first
  if (placesLoaded(places)) queueMicrotask(apply);
  else void places.ready.then(() => requestAnimationFrame(apply));
});
// the reader moving the page before the kept place is put back (a hard reload waits for the places store): their own
// input, not any scroll event, since hold-view pinning the end of a page still laying out fires one too and that
// dropped the kept place
const READER_INPUT = ['wheel', 'touchstart', 'keydown', 'pointerdown'] as const;
createEffect(() => {
  const el = bodyEl();
  if (!el) return;
  const mine = (): void => {
    if (built() && !appliedPlace) userScrolledBeforePlace = true;
    // the reader moves the page: what's above them is there before they reach it
    if (built() && untrack(stage) < untrack(fold0).shown.length) wholeNow();
  };
  for (const t of READER_INPUT) el.addEventListener(t, mine, { capture: true, passive: true });
  onCleanup(() => {
    for (const t of READER_INPUT) el.removeEventListener(t, mine, { capture: true });
  });
});
const onBodyScroll = (e: Event): void => {
  kept = false;
  const el = e.currentTarget as HTMLElement;
  keepShown(el);
  notePlace(el, untrack(chat.chatMode));
};
  return { leave, stepsOpen, setTaskTranscript, showStream, stepsShown, fold, showEarlier, wholeNow, toEnd, onBodyScroll };
}
