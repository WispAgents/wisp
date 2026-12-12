// Undock and Dock as one act (ADR-0211), for every place that offers it: the task's menus (row-menu.ts), ⇧W
// (builtins-later.ts) and a list row dragged out of the window (shell-list's row-reorder.tsx, through @wisp/shell).
// Never on the first screen (ADR-0011): the menu and the main window's Dock listener load it after it.
import type { ExtensionDef, ShellContext } from '../contract.ts';
import { defineExtension } from '../define.ts';
import { rowOf, type MenuRow } from './row-menu.ts';
import '../i18n/lazy.ts';
import { canPopOut, undockTask } from './pop-out.ts';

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

// Dock (ADR-0211): the task window asks the main window to open its task, then closes. A BroadcastChannel, as Design
// mode's dock.ts: same origin, every window of this wisp hears it.
const DOCK = 'wisp.task.dock';
type DockMsg = { readonly t: 'open'; readonly task: string };

/** In a main window: `open(task)` runs when a task window docks. Returns the stop. */
export function onTaskDocked(open: (task: string) => void): () => void {
  if (typeof BroadcastChannel === 'undefined') return () => undefined;
  const ch = new BroadcastChannel(DOCK);
  ch.onmessage = (e: MessageEvent<DockMsg>) => {
    const m = e.data;
    if (m && m.t === 'open' && typeof m.task === 'string' && m.task) open(m.task);
  };
  return () => ch.close();
}

/** In a task window: the task goes back to the main window, and this window closes. */
export function dockTask(task: string): void {
  if (typeof BroadcastChannel !== 'undefined') {
    const ch = new BroadcastChannel(DOCK);
    ch.postMessage({ t: 'open', task } satisfies DockMsg);
    ch.close();
  }
  window.close();
}

/** Open in › New window (⇧W), a task's menus (the row's right-click and More); in the task's own window, Open in › Main
 *  window instead. Registered by the shell's later part (builtins-later.ts): the menus open after the first screen. */
export function windowMenuItems(ctx: ShellContext): ExtensionDef[] {
  const ownTask = (s: MenuRow | undefined): boolean => !!s && isOwnTaskWindow(ctx, s.id);
  const at = (id: string, label: string, icon: string, order: number, run: (s: MenuRow) => void, show: (s: MenuRow | undefined) => boolean): ExtensionDef =>
    defineExtension({
      id,
      attachTo: { id: 'shell.row:menu' },
      component: () => null,
      order,
      if: (p) => show(rowOf(p)),
      bar: { icon, label, priority: order, section: 'open', keys: '⇧W', select: (p) => void ((s) => s && run(s))(rowOf(p)) },
    });
  return [
    at('shell.row.window', 'shell.more.newWindow', 'undock', 105, (s) => void openTaskWindow(ctx, s.id), (s) => !!s && !s.pending && canUndock(ctx) && !ownTask(s)),
    at('shell.row.dock', 'shell.more.mainWindow', 'back', 104, (s) => dockTask(s.id), ownTask),
  ];
}
