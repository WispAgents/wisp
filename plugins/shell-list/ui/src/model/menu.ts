// A row's right-click menu (v1 #786 actions.js taskMenuHtml): the list's own entries in v1's sections and words, with
// the ones other plugins attach to `shell.row:menu` placed by their `bar.section` / `bar.sub` (Rerun with Open, Fork…
// with Rename, View ›, Goal ›, Copy ›, Files ›). The shell's taskMenu lays it out, as it does the open task's More.
// Pure: which items show and what they say.

import { taskMenu, type TaskMenuEntry } from '@wisp/shell/pure';
import type { MenuEntry, MenuItem } from '@wisp/ui/pure';
import type { SessionRow } from '../types.ts';
import { busy } from './row.ts';
import { flatSession } from './wire.ts';
import { canSaveForLater, isForLater } from './sections.ts';
import '../i18n/lazy.ts';

export type RowAction = 'open' | 'rename' | 'copy-id' | 'later' | 'pin' | 'read' | 'done' | 'archive' | 'delete' | 'move-top' | 'move-up' | 'move-down' | 'reset-order';

export interface RowOrderInfo {
  readonly canTop: boolean;
  readonly canUp: boolean;
  readonly canDown: boolean;
  readonly ordered: boolean;
}

export interface MenuInput {
  readonly s: SessionRow;
  readonly t: (key: string) => string;
  /** items other plugins attached to shell.row:menu, already translated, each with its section, submenu and order */
  readonly plugins: readonly TaskMenuEntry[];
  /** keyboard hints are left out on touch screens */
  readonly keys: boolean;
  /** manual reorder actions when the row sits in Needs you, Working, Scheduled or For later */
  readonly order?: RowOrderInfo | undefined;
}

export function rowMenu(m: MenuInput): MenuEntry[] {
  // as the list reads it: a server row keeps its view under `summary` (pinned, unread, forLater…): TRY-17 #30
  const s = flatSession(m.s);
  const { t } = m;
  const k = (key: string): { keys?: string } => (m.keys ? { keys: key } : {});
  const own: TaskMenuEntry[] = [
    { section: 'open', order: -10, entry: { value: 'open', label: t('shell-list.menu.open'), icon: 'expand', ...k('O') } },
    { section: 'task', order: -10, entry: { value: 'rename', label: t('shell-list.menu.rename'), icon: 'pen', ...k('M') } },
    { sub: 'copy', order: -20, entry: { value: 'copy-id', label: t('shell-list.menu.copy-id'), icon: 'copy' } },
  ];
  // Manual ordering in Needs you, Working, Scheduled and For later (Done and Archived ignore it)
  if (m.order) {
    if (m.order.canTop) own.push({ section: 'place', order: -35, entry: { value: 'move-top', label: t('shell-list.menu.move-top'), icon: 'to-top', ...k('⇧T') } });
    if (m.order.canUp) own.push({ section: 'place', order: -34, entry: { value: 'move-up', label: t('shell-list.menu.move-up'), icon: 'arrow-up', ...k('⌥↑') } });
    if (m.order.canDown) own.push({ section: 'place', order: -33, entry: { value: 'move-down', label: t('shell-list.menu.move-down'), icon: 'arrow-down', ...k('⌥↓') } });
    if (m.order.ordered) own.push({ section: 'place', order: -32, entry: { value: 'reset-order', label: t('shell-list.menu.reset-order'), icon: 'replay', ...k('⇧U') } });
  }
  // Save for later, Archive (docs/ux/2026-11-18-desktop.md #6: Mark done / Reopen left the menu; it's the row's hover
  // Done, the open task's Done and E)
  if (isForLater(s)) own.push({ section: 'place', order: -20, entry: { value: 'later', label: t('shell-list.menu.unsave'), icon: 'bookmark', ...k('L') } });
  else if (canSaveForLater(s)) own.push({ section: 'place', order: -20, entry: { value: 'later', label: t('shell-list.menu.save'), icon: 'bookmark', ...k('L') } });
  if (s.archived) own.push({ section: 'place', order: -10, entry: { value: 'archive', label: t('shell-list.menu.unarchive'), icon: 'archive', ...k('A') } });
  else if (!busy(s)) own.push({ section: 'place', order: -10, entry: { value: 'archive', label: t('shell-list.menu.archive'), icon: 'archive', ...k('A') } });
  // Pin and Mark read: with Rename and Save for later (taskMenu's group 2)
  const after: MenuItem[] = [{ value: 'pin', label: t(s.pinned ? 'shell-list.menu.unpin' : 'shell-list.menu.pin'), icon: 'pin' }];
  if (!busy(s)) after.push({ value: 'read', label: t(s.unread ? 'shell-list.menu.mark-read' : 'shell-list.menu.mark-unread'), icon: 'eye' });
  return taskMenu({
    entries: [...own, ...m.plugins],
    danger: [{ value: 'delete', label: t('shell-list.menu.delete'), icon: 'trash', danger: true, ...k('⌫') }],
    after,
    t,
  });
}
