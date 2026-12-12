// Builds the ListEnv once per mounted list: the shell's alien signals turned into Solid accessors
// (navigation, the keyboard's task, the agents), one clock for the rows' times owned by a child of
// the plugin's scope (so it stops with the list), the action context, and the list's local state.

import { createEffect, createMemo, createSelector, createSignal, onCleanup } from 'solid-js';
import { useSignal } from '@wisp/ui';
import { ownerOf, waitingToSend, type EntityKey, type PluginClient } from '@wisp/client';
import type { HarnessUiDef, ShellContext } from '@wisp/shell/contract';
import type { ActionCtx } from '../actions.ts';
import type { MemberRow } from '../model/crew-face.ts';
import { flatten, taskKeys } from '../model/flat.ts';
import { machineLabelKey } from '../model/machine.ts';
import { modelOf } from '../state.ts';
import { KIND, type Load } from '../types.ts';
import type { ActionsMod, ListEnv, RowReorderMod, SwipeRunMod } from './env.ts';
import { kitT } from './say.ts';
import '../i18n/lazy.ts';

/** how often the rows' times move on */
export const TICK_MS = 30_000;

export function buildEnv(shell: ShellContext, client: PluginClient): ListEnv {
  const model = modelOf(client);
  // the project the top bar's chips picked: the list shows it (one filter, v1 wisp.filter)
  const picked = useSignal(shell.projectFilter?.value ?? (() => undefined));
  createEffect(() => {
    const f = picked();
    if (f !== undefined && f !== model.view.value().filter) model.setFilter(f);
  });
  // the phone apps' computer filter (the Tasks bar's title): 'all', or one gone from the phone, is every computer
  const computer = useSignal(shell.computerFilter?.value ?? (() => 'all'));
  const peers = useSignal(client.peers.list());
  createEffect(() => {
    const c = computer();
    model.setComputer(c && c !== 'all' && peers().includes(c as never) ? c : undefined);
  });
  const nav = useSignal(shell.nav);
  const selected = useSignal(shell.selection.get);
  const agents = useSignal(model.agents);
  const sections = useSignal(model.sections);
  const load = useSignal(client.entities.row<Load>(KIND.load, 'here' as EntityKey));
  const scope = client.scope.child('list');
  onCleanup(() => scope.dispose());
  const [now, setNow] = createSignal(scope.timers.now());
  scope.interval(TICK_MS, () => setNow(scope.timers.now()));
  const [menuFor, setMenuFor] = createSignal<EntityKey | undefined>(undefined);
  const [deleting, askDelete] = createSignal<EntityKey | undefined>(undefined);
  const [reorderMod, setReorderMod] = createSignal<RowReorderMod | undefined>(undefined);
  const swipes = shell.platform.phone;
  let actionsMod: ActionsMod | undefined;
  let swipeMod: SwipeRunMod | undefined;
  const loadActions = (): Promise<ActionsMod> => (actionsMod ? Promise.resolve(actionsMod) : import('../actions.ts').then((m) => (actionsMod = m)));
  const loadSwipe = (): Promise<SwipeRunMod> => (swipeMod ? Promise.resolve(swipeMod) : import('./swipe-run.ts').then((m) => (swipeMod = m)));
  const warmAfter = (): void => {
    void loadActions();
    if (swipes) void loadSwipe();
    else void import('./row-reorder.tsx').then(setReorderMod);
  };
  if (shell.afterFirstScreen) shell.afterFirstScreen(warmAfter);
  else warmAfter();
  const act = (fn: (m: ActionsMod) => void): void => {
    if (actionsMod) fn(actionsMod);
    else void loadActions().then(fn);
  };
  const swipeAct = (fn: (m: SwipeRunMod) => void): void => {
    if (swipeMod) fn(swipeMod);
    else void loadSwipe().then(fn);
  };
  const open = createMemo(() => {
    const m = nav().main;
    return m.kind === 'task' ? (m.id as unknown as EntityKey) : undefined;
  });
  const isOpen = createSelector(open);
  const isSelected = createSelector(selected);
  const split = createMemo(() => nav().layout === 'split');
  // hoisted list-wide signals so mounted TaskRows don't each allocate 9+ useSignal bridges
  const picking = useSignal(shell.listSelect?.on ?? (() => false));
  const pickedKeys = useSignal(shell.listSelect?.keys ?? (() => [] as readonly string[]));
  const pickedSet = createMemo(() => (picking() ? new Set(pickedKeys()) : undefined));
  const isPicked = (key: string): boolean | undefined => {
    const set = pickedSet();
    return set === undefined ? undefined : set.has(key);
  };
  const crewMembers = useSignal(client.entities.list<MemberRow>('crew_member'));
  const extHead = useSignal(shell.extensions('shell.row:head'));
  const extHover = useSignal(shell.extensions('shell.row:hover'));
  const extBottom = useSignal(shell.extensions('shell.row:bottom'));
  const rowExt = { head: createMemo(() => extHead().length > 0), hover: createMemo(() => extHover().length > 0), bottom: createMemo(() => extBottom().length > 0) };
  // the rows a command waits to send for: one set for the list, it changes only when a command or a computer does
  const waiting = useSignal(() => waitingToSend(client.entities.pending()(), (peer) => client.peers.status(peer)().kind === 'online'));
  const here = createMemo(() => shell.t(machineLabelKey(load()?.platform)));
  // a harness by the name its plugin registered ("Codex"), on every line of a row, as the run line names it (audit D #2)
  const harnesses = useSignal(shell.harnesses());
  const harnessesById = createMemo(() => {
    const m = new Map<string, HarnessUiDef>();
    for (const h of harnesses()) m.set(h.id, h);
    return m;
  });
  const named = (id: string): string | undefined => harnessesById().get(id)?.name;
  /** the keyboard moves to the row's neighbour when the row it is on leaves the list */
  const handOff = (key: EntityKey): void => {
    if (selected() !== key) return;
    const order = taskKeys(flatten(model.sections(), { toggled: new Set(model.view.value().toggled), open: open(), split: split() }));
    const i = order.indexOf(key);
    shell.selection.set(order[i + 1] ?? order[i - 1]);
  };
  const pressed: { key: string | undefined } = { key: undefined };
  const actions: ActionCtx = { client, t: shell.t, toast: shell.toast, now: () => scope.timers.now(), handOff };
  const sandbox = shell.t('shell-list.run.sandbox');
  const timeT = kitT(shell.t);
  // bitmask of orderable sections with >=2 rows so rowReorder only re-runs when a section crosses 1↔2
  const orderable = createMemo(() => {
    const s = sections();
    return (s.needs.length >= 2 ? 1 : 0) | (s.working.length >= 2 ? 2 : 0) | (s.scheduled.length >= 2 ? 4 : 0) | (s.forLater.length >= 2 ? 8 : 0);
  });
  const env: ListEnv = {
    shell,
    client,
    model,
    actions,
    now,
    open,
    isOpen,
    selected,
    isSelected,
    pressed,
    split,
    swipes,
    keys: !shell.platform.mobile,
    sections,
    picking,
    isPicked,
    crewMembers,
    harnessesById,
    rowExt,
    agents,
    named,
    // rowView only uses `open` when `!split`, so in desktop split mode switching tasks never re-runs rowView on any row
    rowCtx: (key) => ({ split: split(), open: split() ? false : isOpen(key), swipes, here: here(), sandbox, agents: agents(), named, waiting: waiting().has(key), defaultModel: (s) => shell.defaultModel?.(s.agent, { peer: ownerOf(key), cwd: s.cwd }) }),
    timeT,
    openTask: (key) => {
      pressed.key = key;
      shell.selection.set(key);
      client.navigate({ t: 'openTask', id: key as never });
      act((m) => m.readOnOpen(actions, key));
    },
    menuFor,
    // a row's menu also makes it the keyboard's row (v1 feed.js contextmenu: setFocus, no scroll), so it shows as
    // picked, its actions in view, while the menu is up
    setMenuFor: (key) => {
      pressed.key = key;
      shell.selection.set(key);
      setMenuFor(key);
    },
    menuAt: (key, el) => {
      setMenuFor(key);
      // the one row menu is a context menu around the list: open it under the button
      const r = el.getBoundingClientRect();
      el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left, clientY: r.bottom }));
    },
    deleting,
    // the shell's one Rename task dialog (QA round 15 #2: the head and the row had two)
    askRename: (key) => key && client.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'shell.rename' as never, params: { id: key } } }),
    askDelete: (key) => askDelete(() => key),
    reorderMod,
    rowReorder: (section, orderId, task) => {
      const m = reorderMod();
      if (!m || (!section && !task)) return undefined;
      void orderable();
      return m.rowReorderAttrs(env, section, orderId, task);
    },
    act,
    swipeAct,
  };
  return env;
}
