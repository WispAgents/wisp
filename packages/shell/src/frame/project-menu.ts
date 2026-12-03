// A project's right-click menu (v1 projects.js projectMenu, #663): Edit project… (its name and colour, in a small
// dialog) and Remove project (asked first), wherever a project is a row: the ⌘P switcher, ⌘K's Projects, New task's
// place list, and the top bar's project selector. DOM-free: the dialogs are lazy overlays (ProjectEditDialog.tsx,
// ProjectRemoveDialog.tsx).
import type { MenuEntry } from '@wisp/ui';
import type { ShellContext } from '../contract.ts';
import { parsePick, pickValue } from './project-pick.ts';
import { nameFor } from './project-names.ts';

/** The Edit project dialog's overlay id: `{ id, peer }`, the project's name and its computer. */
export const PROJECT_EDIT = 'shell.project-edit';
/** The Remove project ask's overlay id: `{ id, peer }`. */
export const PROJECT_REMOVE = 'shell.project-remove';

export interface ProjectRef {
  readonly id: string;
  /** the computer it's on; absent: this one */
  readonly peer?: string | undefined;
}

/** The menu's entries and what each does. */
export function projectMenu(ctx: ShellContext, p: ProjectRef): { readonly items: readonly MenuEntry[]; select(value: string): void } {
  const params = { id: p.id, peer: p.peer ?? ctx.client.home() };
  return {
    items: [
      { value: 'edit', label: ctx.t('shell.projects.menu.edit'), icon: 'pen' },
      { value: 'remove', label: ctx.t('shell.projects.menu.remove'), icon: 'trash', danger: true },
    ],
    select: (v) => {
      if (v !== 'edit' && v !== 'remove') return;
      ctx.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: (v === 'edit' ? PROJECT_EDIT : PROJECT_REMOVE) as never, params } });
    },
  };
}

/** What saving Edit project sends: a new name (a resource name, as the Projects sheet's rename makes it) and/or a new
 *  colour; nothing when neither changed or the name is blank. */
export function editPlan(
  p: { readonly id: string; readonly name: string; readonly color: string },
  name: string,
  color: string,
  taken: readonly string[],
): { readonly to?: string; readonly color?: string } {
  const typed = name.trim();
  if (!typed) return {};
  const to = typed === p.name ? p.id : nameFor(typed, taken.filter((x) => x !== p.id));
  return { ...(to !== p.id && { to }), ...(color !== p.color && { color }) };
}

/** The list's pick after a project is renamed (`from` → `to`) or removed (`to` undefined): it follows the project, so a
 *  list filtered on it stays on it, or goes back to All when it was the only one picked. */
export function pickAfter(value: string, from: string, to?: string): string {
  const ids = parsePick(value);
  if (!ids.includes(from)) return value;
  return pickValue(to ? ids.map((x) => (x === from ? to : x)) : ids.filter((x) => x !== from));
}
