// Undock and Dock as one act (ADR-0211), for every place that offers it: the task's menus (row-menu.ts), ⇧W
// (builtins-later.ts) and a list row dragged out of the window (shell-list's row-reorder.tsx, through @wisp/shell).
import type { ShellContext } from '../contract.ts';
import { canPopOut, undockTask } from './pop-out.ts';
import { dockTask } from './solo.ts';

type Ctx = Pick<ShellContext, 'platform' | 'nav' | 'navigate' | 'toast' | 't' | 'taskWindow'>;

const openHere = (ctx: Pick<ShellContext, 'nav'>): string | undefined => {
  const m = ctx.nav().main;
  return m.kind === 'task' ? String(m.id) : undefined;
};

/** Whether this window is `task`'s own: there, the act docks it rather than opening it again. */
export const isOwnTaskWindow = (ctx: Pick<ShellContext, 'nav' | 'taskWindow'>, task: string): boolean => ctx.taskWindow === true && openHere(ctx) === task;

/** Whether this device can undock at all (a phone can't). */
export const canUndock = (ctx: Pick<ShellContext, 'platform'>): boolean => canPopOut(ctx.platform);

/** `task` in a window of its own; the main window, if it had that task open, goes Home so it isn't shown twice. A
 *  refused popup says so. Returns whether the window opened. */
export function openTaskWindow(ctx: Ctx, task: string): boolean {
  if (!undockTask(ctx, task)) {
    if (canPopOut(ctx.platform)) ctx.toast.error(ctx.t('shell.more.newWindowFailed'));
    return false;
  }
  if (!ctx.taskWindow && openHere(ctx) === task) ctx.navigate({ t: 'home' });
  return true;
}

/** ⇧W: in a task's own window, Dock; anywhere else, Undock. */
export function toggleTaskWindow(ctx: Ctx, task: string): boolean {
  if (isOwnTaskWindow(ctx, task)) {
    dockTask(task);
    return true;
  }
  return openTaskWindow(ctx, task);
}
