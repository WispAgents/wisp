// Navigation, kind 3 (plan §4.6.4): one state for what's open, one pure reducer that writes it.
// Intents name what the user did; the reducer decides what that means, so the rules v1 learned
// one bug at a time live here, with tests:
//   #573 #574  Open on a toast closes the viewer or dialog over the page
//   #354       Mark done / Archive / Delete on the open task goes Home, not to the next task
//   #406       renaming a task keeps it open
//   back       pops the top overlay, then the side pane, then main (to Home)
//   stepping   Next / Previous task (a phone's swipe and its menu twins, j/k) replaces the open task, like a pager,
//              so Back returns to where the user came from, not through every task stepped past (v1 replaced too)
//   pick       a crew member picked on the rail stays picked while one of their tasks is open (v1 crew.js crewPick):
//              the rail keeps their face on, the list their jobs, the tint their colour. Home, a view or All drop it
// What's open is never stored on entities.

import { assertNever, type CrewId, type ExtensionId, type Json, type SessionId } from './types.ts';

export type Layout = 'split' | 'stack';
export type Main = { kind: 'home' } | { kind: 'task'; id: SessionId } | { kind: 'crew'; id: CrewId } | { kind: 'view'; id: ExtensionId; params: Json };
/** `changes` with `file`: that file of the task's folder in the file view (Back goes to Changes). Additive (2026-11-11). */
/** `task`: another task's own page beside the open one (`/side`, ADR-0224): it goes when the open task changes. Additive (2026-12-21). */
export type Side = { kind: 'none' } | { kind: 'task'; id: SessionId } | { kind: 'changes'; id: SessionId; file?: string } | { kind: 'shell' | 'pr' | 'preview'; id: SessionId } | { kind: 'view'; id: ExtensionId };
export type Overlay = { kind: 'viewer' | 'dialog' | 'sheet'; id: ExtensionId; params: Json };

export type Nav = {
  layout: Layout; // from width, never set by features
  main: Main;
  side: Side;
  overlays: readonly Overlay[]; // a stack: the last one is on top and active
  /** The crew member picked on the rail: their page, or a task opened while they were picked (in the URL as `?crew=`).
   *  Absent when nothing is picked. Additive (2026-12-02). */
  pick?: CrewId;
};

/** Where an Open on a toast or a notification goes. */
export type Target = { to: 'main'; main: Main } | { to: 'side'; main: Main; side: Side } | { to: 'overlay'; overlay: Overlay };

export type Intent =
  /** `replace`: the task takes the open one's place in history (no entry of its own: stepping to the next / previous
   *  task). Additive (2026-11-15). */
  | { t: 'openTask'; id: SessionId; replace?: boolean }
  | { t: 'openCrew'; id: CrewId }
  | { t: 'openView'; id: ExtensionId; params: Json }
  | { t: 'home' }
  | { t: 'openSide'; side: Exclude<Side, { kind: 'none' }> }
  | { t: 'toggleSide'; side: Exclude<Side, { kind: 'none' }> }
  | { t: 'closeSide' }
  /** `replace`: the overlay takes the open one's place in history (Settings switching panes beside its list: Back
   *  leaves Settings, not each pane). Additive (2026-11-17, TRY-26). */
  | { t: 'openOverlay'; overlay: Overlay; replace?: boolean }
  /** closes the top overlay, or the one named and everything above it */
  | { t: 'closeOverlay'; id?: ExtensionId }
  | { t: 'back' }
  | { t: 'markDone'; id: SessionId }
  | { t: 'archive'; id: SessionId }
  | { t: 'delete'; id: SessionId }
  | { t: 'rename'; id: SessionId }
  | { t: 'openFromToast'; target: Target }
  /** All on the rail, or a task that isn't the picked member's: the pick goes; their page goes Home, an open task stays.
   *  Additive (2026-12-02). */
  | { t: 'unpick' }
  /** `splitAt`: the width from which this window splits (the phone apps' `phoneSplitAt`); v1's 900 when absent.
   *  Additive (2026-12-06). */
  | { t: 'resize'; width: number; splitAt?: number }
  /** the URL changed under us (Back button, a shared link, a notification) */
  | { t: 'restore'; to: Omit<Nav, 'layout'> };

/** v1's split breakpoint (web/js/spell-schema.js SPLIT_MIN_WIDTH). */
export const SPLIT_MIN_WIDTH = 900;

export const HOME: Main = { kind: 'home' };
export const NO_SIDE: Side = { kind: 'none' };

/** The phone apps' split (design/mobile.md §A.3): M3's expanded width class, where list-detail starts, so a tablet or an
 *  unfolded foldable (841 dp wide) has the list and the task side by side. */
export const PHONE_SPLIT_MIN_WIDTH = 840;
/** Under it the window is a phone in landscape (the compact height class, owner 2026-12-04). */
const PHONE_REGULAR_HEIGHT = 480;

/** Where the phone apps split: 840 on a tablet or a foldable, v1's 900 on a phone in landscape, whose side by side
 *  (option A, ios-landscape.css / android-landscape.css) is laid out from 900. */
export function phoneSplitAt(height: number): number {
  return height >= PHONE_REGULAR_HEIGHT ? PHONE_SPLIT_MIN_WIDTH : SPLIT_MIN_WIDTH;
}

export function layoutFor(width: number, splitAt: number = SPLIT_MIN_WIDTH): Layout {
  return width >= splitAt ? 'split' : 'stack';
}

export function initialNav(width: number, splitAt?: number): Nav {
  return { layout: layoutFor(width, splitAt), main: HOME, side: NO_SIDE, overlays: [] };
}

/** Changes and PR are one page (Review, ADR-0225) under two names: either's key puts it away. A file open in the editor
 *  is over it, so its key brings the page back. */
const page = (s: Side): Side => (s.kind === 'pr' ? { kind: 'changes', id: s.id } : s);
const sideTask = (s: Side): SessionId | undefined => (s.kind === 'none' || s.kind === 'view' || s.kind === 'task' ? undefined : s.id);
/** the pane is bound to the open task, not to a task of its own: a view, or a task beside it */
const besideTask = (s: Side): SessionId | undefined => (s.kind === 'task' ? s.id : undefined);
const mainTask = (m: Main): SessionId | undefined => (m.kind === 'task' ? m.id : undefined);
const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

export function sameNav(a: Nav, b: Nav): boolean {
  return same(a, b);
}

/**
 * A new main is a new context. Overlays over the old one close, and a side pane bound to another
 * task closes too: the shell of task A must never sit beside task B. Leaving tasks (Home, Crew,
 * a main view) closes the side pane too so an empty panel column never stays beside the composer.
 */
function toMain(nav: Nav, main: Main): Nav {
  const st = sideTask(nav.side);
  // a task beside the open one belongs there: any other task (itself too, opened as the page) leaves it behind
  const strayed = besideTask(nav.side) !== undefined && mainTask(nav.main) !== mainTask(main);
  const side = main.kind !== 'task' || strayed || (st !== undefined && st !== mainTask(main)) ? NO_SIDE : nav.side;
  if (same(nav.main, main) && same(nav.side, side) && nav.overlays.length === 0) return nav;
  return { ...nav, main, side, overlays: [] };
}

/** The side a URL may ask for beside `main`: none on Home, a task only beside another task. */
export function keptSide(main: Main, side: Side): Side {
  if (side.kind === 'none') return side; // the same object: nothing dropped
  if (main.kind === 'home') return NO_SIDE;
  const beside = besideTask(side);
  return beside !== undefined && (main.kind !== 'task' || main.id === beside) ? NO_SIDE : side;
}

function toSide(nav: Nav, side: Side): Nav {
  const beside = besideTask(side);
  // beside a task only, never beside itself: from anywhere else it opens as the page
  if (beside !== undefined && (nav.main.kind !== 'task' || nav.main.id === beside)) return toMain(nav, { kind: 'task', id: beside });
  const st = sideTask(side);
  // a task's pane opens beside that task: from anywhere else it brings the task along
  const main: Main = st !== undefined && mainTask(nav.main) !== st ? { kind: 'task', id: st } : nav.main;
  // Home (the composer) never has a side pane
  if (main.kind === 'home') return nav;
  const next = { ...nav, main, side };
  return same(next, nav) ? nav : next;
}

function closeOverlay(nav: Nav, id: ExtensionId | undefined): Nav {
  if (nav.overlays.length === 0) return nav;
  if (id === undefined) return { ...nav, overlays: nav.overlays.slice(0, -1) };
  const i = nav.overlays.findIndex((o) => o.id === id);
  return i < 0 ? nav : { ...nav, overlays: nav.overlays.slice(0, i) };
}

/** The task leaves its list (done, archived, deleted): if it was open, Home (#354). */
function leaveTask(nav: Nav, id: SessionId): Nav {
  const openMain = mainTask(nav.main) === id;
  const openSide = sideTask(nav.side) === id || besideTask(nav.side) === id;
  if (!openMain && !openSide) return nav;
  // a picked member's task: back to their page, where it was opened from (the rail stays on them)
  const away: Main = nav.pick ? { kind: 'crew', id: nav.pick } : HOME;
  return { ...nav, main: openMain ? away : nav.main, side: NO_SIDE, overlays: openMain ? [] : nav.overlays };
}

function back(nav: Nav): Nav {
  if (nav.overlays.length > 0) return { ...nav, overlays: nav.overlays.slice(0, -1) };
  if (nav.side.kind !== 'none') return { ...nav, side: NO_SIDE };
  if (nav.main.kind !== 'home') return { ...nav, main: HOME };
  return nav;
}

/** Open on a toast: the target comes into view, so nothing may stay over it (#573, #574). */
function fromToast(nav: Nav, target: Target): Nav {
  const bare: Nav = { ...nav, overlays: [] };
  let next: Nav;
  switch (target.to) {
    case 'main':
      next = toMain(bare, target.main);
      break;
    case 'side':
      next = toSide(toMain(bare, target.main), target.side);
      break;
    case 'overlay':
      next = { ...bare, overlays: [target.overlay] };
      break;
    default:
      return assertNever(target, 'toast target');
  }
  return same(next, nav) ? nav : next;
}

/** Who's picked after `intent`: the member whose page is open, else the pick a task keeps (or the URL's, on restore). */
function pickAfter(prev: Nav, next: Nav, intent: Intent): CrewId | undefined {
  if (next.main.kind === 'crew') return next.main.id;
  if (next.main.kind !== 'task' || intent.t === 'unpick') return undefined;
  return intent.t === 'restore' ? intent.to.pick : prev.pick;
}

/** The one writer of navigation state. Pure; returns `nav` itself when nothing changes. */
export function navigate(nav: Nav, intent: Intent): Nav {
  const next = step(nav, intent);
  const pick = pickAfter(nav, next, intent);
  if (next.pick === pick) return next;
  const { pick: _was, ...rest } = next;
  return pick === undefined ? rest : { ...rest, pick };
}

function step(nav: Nav, intent: Intent): Nav {
  switch (intent.t) {
    case 'openTask':
      return toMain(nav, { kind: 'task', id: intent.id });
    case 'openCrew':
      return toMain(nav, { kind: 'crew', id: intent.id });
    case 'openView':
      return toMain(nav, { kind: 'view', id: intent.id, params: intent.params });
    case 'home':
      return toMain(nav, HOME);
    case 'openSide':
      return toSide(nav, intent.side);
    case 'toggleSide':
      return same(page(nav.side), page(intent.side)) ? { ...nav, side: NO_SIDE } : toSide(nav, intent.side);
    case 'closeSide':
      return nav.side.kind === 'none' ? nav : { ...nav, side: NO_SIDE };
    case 'openOverlay': {
      const top = nav.overlays.at(-1);
      if (top && same(top, intent.overlay)) return nav; // a double click opens one
      return { ...nav, overlays: [...nav.overlays.filter((o) => o.id !== intent.overlay.id), intent.overlay] };
    }
    case 'closeOverlay':
      return closeOverlay(nav, intent.id);
    case 'back':
      return back(nav);
    case 'markDone':
    case 'archive':
    case 'delete':
      return leaveTask(nav, intent.id);
    case 'rename':
      return nav; // #406: editing the title is not a navigation
    case 'openFromToast':
      return fromToast(nav, intent.target);
    case 'unpick':
      return nav.main.kind === 'crew' ? toMain(nav, HOME) : nav;
    case 'resize': {
      const layout = layoutFor(intent.width, intent.splitAt);
      return layout === nav.layout ? nav : { ...nav, layout };
    }
    case 'restore': {
      const side = keptSide(intent.to.main, intent.to.side);
      const next: Nav = { layout: nav.layout, main: intent.to.main, side, overlays: intent.to.overlays, ...(intent.to.pick !== undefined && { pick: intent.to.pick }) };
      return same(next, nav) ? nav : next;
    }
    default:
      return assertNever(intent, 'navigation intent');
  }
}

/** Intents that make a history entry (Back undoes them); the rest replace the current one. */
export function pushes(intent: Intent): boolean {
  switch (intent.t) {
    case 'openTask':
      return intent.replace !== true;
    case 'openOverlay':
      return intent.replace !== true;
    case 'openCrew':
    case 'openView':
    case 'home':
    case 'openSide':
    case 'toggleSide':
    case 'openFromToast':
      return true;
    case 'closeSide':
    case 'closeOverlay':
    case 'back':
    case 'markDone':
    case 'archive':
    case 'delete':
    case 'rename':
    case 'resize':
    case 'restore':
    case 'unpick':
      return false;
    default:
      return assertNever(intent, 'navigation intent');
  }
}
