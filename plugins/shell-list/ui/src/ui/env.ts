// What every piece of the list shares while it is on screen: the shell's context, the model, one
// ticking clock for the rows' times, and the list's own UI state (the row whose menu is open, the
// rename and delete dialogs). A context, so a row needs no props beyond its key.

import { createContext, useContext, type Accessor, type JSX } from 'solid-js';
import type { EntityKey, PluginClient } from '@wisp/client';
import type { HarnessUiDef, ShellContext } from '@wisp/shell/contract';
import type { ReorderAttrs, Translate } from '@wisp/ui';
import type { ActionCtx } from '../actions.ts';
import type { SectionId, Sections } from '../model/sections.ts';
import type { ListModel } from '../state.ts';
import type { MemberRow } from '../model/crew-face.ts';
import type { RowContext } from '../model/row.ts';
import type { Agent, Row } from '../types.ts';

export type ActionsMod = typeof import('../actions.ts');
export type SwipeRunMod = typeof import('./swipe-run.ts');

export interface RowReorderMod {
  readonly rowReorderAttrs: (env: ListEnv, section: SectionId | undefined, orderId: string, task?: string) => ReorderAttrs | undefined;
  readonly OrderButtons: (props: { readonly section: SectionId | undefined; readonly orderId: string }) => JSX.Element;
}

export interface ListEnv {
  readonly shell: ShellContext;
  readonly client: PluginClient;
  readonly model: ListModel;
  readonly actions: ActionCtx;
  readonly now: Accessor<number>;
  /** the open task's key, from navigation */
  readonly open: Accessor<EntityKey | undefined>;
  /** O(2) selector: true only for the open task's key */
  readonly isOpen: (key: EntityKey | undefined) => boolean;
  /** the task the keyboard is on */
  readonly selected: Accessor<string | undefined>;
  /** O(2) selector: true only for the keyboard-selected task's key */
  readonly isSelected: (key: string | undefined) => boolean;
  /** the row the pointer just picked (a click, a right-click, its menu's Open): it is on screen already, so the list
   * doesn't scroll to it; the list reads and clears it when the selection moves */
  readonly pressed: { key: string | undefined };
  readonly split: Accessor<boolean>;
  /** swipes mark done on this device (the phone app) */
  readonly swipes: boolean;
  /** keyboard hints are shown (not on touch screens) */
  readonly keys: boolean;
  /** hoisted list-wide signals so mounted rows don't each allocate 9+ useSignal bridges */
  readonly sections: Accessor<Sections>;
  readonly picking: Accessor<boolean>;
  readonly isPicked: (key: string) => boolean | undefined;
  readonly crewMembers: Accessor<readonly MemberRow[]>;
  readonly harnessesById: Accessor<ReadonlyMap<string, HarnessUiDef>>;
  readonly rowExt: { readonly head: Accessor<boolean>; readonly hover: Accessor<boolean>; readonly bottom: Accessor<boolean> };
  readonly rowCtx: (key: EntityKey) => RowContext;
  /** cached kit translator for <Time> so scrolling rows don't allocate a closure each */
  readonly timeT: Translate;
  openTask(key: EntityKey): void;
  readonly agents: Accessor<ReadonlyMap<string, Row<Agent>>>;
  /** a harness's name as its plugin registered it, if it has one (RowContext.named) */
  readonly named: (id: string) => string | undefined;
  /** the row whose menu is open (or about to: a right-click sets it before the menu reads it) */
  readonly menuFor: Accessor<EntityKey | undefined>;
  setMenuFor(key: EntityKey): void;
  /** the More button: the shared row menu opens under it */
  menuAt(key: EntityKey, el: HTMLElement): void;
  readonly deleting: Accessor<EntityKey | undefined>;
  askRename(key: EntityKey | undefined): void;
  askDelete(key: EntityKey | undefined): void;
  /** lazy desktop hover-only reorder controls & drag handlers (loaded after first screen; undefined on phone) */
  readonly reorderMod?: Accessor<RowReorderMod | undefined>;
  /** drag-to-reorder attrs for a row (reactive on sections + lazy module load; undefined on phone or before load); with
   *  `task` (a task's key), dragged out of the window it opens in a window of its own (ADR-0211), in any section */
  readonly rowReorder?: (section: SectionId | undefined, orderId: string, task?: string) => ReorderAttrs | undefined;
  /** run an action from actions.ts (preloaded right after first screen so clicks stay synchronous) */
  act(fn: (m: ActionsMod) => void): void;
  /** run a phone swipe action (preloaded right after first screen on phone) */
  swipeAct(fn: (m: SwipeRunMod) => void): void;
}

export const Env = createContext<ListEnv>();

export function useEnv(): ListEnv {
  const e = useContext(Env);
  if (!e) throw new Error('a list row renders inside TaskList');
  return e;
}
