// Design on and off for a task (the head's Design, ⇧D, ⌘K, the agent's suggestion card): the stage opens beside the
// task (the list hides, the chat narrows: the view is `focus`, ADR-0182); again, it closes. Undocked, it brings that
// window forward instead.
import type { Intent, Nav, SessionId } from '@wisp/client';
import { popOut } from '@wisp/shell';
import { DESIGN_VIEW, undocked } from './dock.ts';

/** Whether `task`'s stage is beside it now. */
export const designOpen = (nav: Nav, task: string): boolean => nav.side.kind === 'view' && String(nav.side.id) === DESIGN_VIEW && nav.main.kind === 'task' && sameTask(String(nav.main.id), task);

const sameTask = (a: string, b: string): boolean => a === b || a.slice(a.indexOf(':') + 1) === b.slice(b.indexOf(':') + 1);

export interface Opener {
  readonly navigate: (intent: Intent) => void;
  /** the shell's (a window to bring forward when undocked); the palette's client has none */
  readonly platform?: Parameters<typeof popOut>[0]['platform'] | undefined;
}

/** Opens (or, `toggle`, closes) the stage beside `task`. */
export function openDesign(o: Opener, nav: Nav, task: string, toggle = true): void {
  if (toggle && designOpen(nav, task)) return o.navigate({ t: 'closeSide' });
  // undocked: Undock again names the same window, which brings it forward
  if (undocked().has(task) && o.platform && popOut({ platform: o.platform, nav: () => nav }, { kind: 'view', id: DESIGN_VIEW as never })) return;
  if (nav.main.kind !== 'task' || !sameTask(String(nav.main.id), task)) o.navigate({ t: 'openTask', id: task as SessionId });
  o.navigate({ t: 'openSide', side: { kind: 'view', id: DESIGN_VIEW as never } });
}
