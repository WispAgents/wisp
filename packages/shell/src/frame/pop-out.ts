// A side pane in a window of its own (ADR-0182, Design mode's Undock): the same app at the pane's address with
// `window=side`, which draws that pane alone (App.tsx). The desktop app makes it a second window (main.rs
// on_new_window: a wisp page with the opener's features); a browser, a popup. A phone has no windows to open.
import { encodeNav, type Main, type Nav, type Side } from '@wisp/client';
import type { Platform } from '../platform/types.ts';
import { SOLO } from './solo.ts';


/** The address of `side`'s own window: beside its task (a task's pane), or beside the task open now (a view). */
export function soloUrl(nav: Pick<Nav, 'main'>, side: Exclude<Side, { kind: 'none' }>): string | undefined {
  const main: Main | undefined = side.kind === 'view' || side.kind === 'task' ? (nav.main.kind === 'task' ? nav.main : undefined) : { kind: 'task', id: side.id };
  if (!main) return undefined;
  const at = encodeNav({ main, side, overlays: [] });
  return `${at}${at.includes('?') ? '&' : '?'}${SOLO}=side`;
}

/** Whether this device opens windows at all (a phone doesn't). */
export const canPopOut = (platform: Pick<Platform, 'phone' | 'mobile'>): boolean => !platform.phone && !platform.mobile;

/** Opens `side` beside the open task in a window of its own (the desktop app: a second window; a browser: a popup);
 *  false where it can't (a phone, no task beside it, a browser that blocked the popup). Exported for the UI that offers
 *  it, not a method of the shell: the first screen never loads it (ADR-0011). */
export function popOut(shell: { readonly platform: Pick<Platform, 'phone' | 'mobile' | 'kind'>; readonly nav: () => Pick<Nav, 'main'> }, side: Exclude<Side, { kind: 'none' }>): boolean {
  const { platform } = shell;
  const nav = shell.nav();
  if (!canPopOut(platform)) return false;
  const url = soloUrl(nav, side);
  if (!url) return false;
  // one window per pane and task: Undock again brings that one forward
  const name = `wisp-${side.kind === 'view' ? side.id : side.kind}-${nav.main.kind === 'task' ? nav.main.id : ''}`.replace(/[^\w-]/g, '_');
  const w = window.open(url, name, 'popup,width=1180,height=860');
  // the desktop app makes the window itself and may hand back nothing
  return w !== null || platform.kind === 'desktop';
}

/** The address of a task's own window (ADR-0211): the task, its side pane if it's the one open here, `window=task`. */
export function taskWindowUrl(nav: Pick<Nav, 'main' | 'side'>, task: string): string {
  const here = nav.main.kind === 'task' && nav.main.id === task;
  const at = encodeNav({ main: { kind: 'task', id: task as never }, side: here ? nav.side : { kind: 'none' }, overlays: [] });
  return `${at}${at.includes('?') ? '&' : '?'}${SOLO}=task`;
}

/** Undock (ADR-0211): `task` in a window of its own, the task page alone (no rail, no list); the desktop app makes it a
 *  second window, a browser a popup. One window per task: Undock again brings that one forward. False where it can't
 *  (a phone, a browser that blocked the popup). */
export function undockTask(shell: { readonly platform: Pick<Platform, 'phone' | 'mobile' | 'kind'>; readonly nav: () => Pick<Nav, 'main' | 'side'> }, task: string): boolean {
  const { platform } = shell;
  if (!canPopOut(platform)) return false;
  const name = `wisp-task-${task}`.replace(/[^\w-]/g, '_');
  const w = window.open(taskWindowUrl(shell.nav(), task), name, 'popup,width=960,height=860');
  return w !== null || platform.kind === 'desktop';
}
