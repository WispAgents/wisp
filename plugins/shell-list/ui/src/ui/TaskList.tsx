// The task list (v1's feed in the sidebar): the project chips, what plugins put on top, then every
// section in one VirtualList (5k tasks: only the rows on screen exist), with one shared row menu.
// Server data comes from the entity store through the model's memoised sections; what's open comes
// from navigation; the rest (whose menu is open, the dialogs) is local to this list.

import { createEffect, createMemo, createSignal, For, lazy, on, onCleanup, Show, untrack, type JSX } from 'solid-js';
import { Button, ContextMenu, EmptyState, FoldHead, Skeleton, Stack, VirtualList, feedDoneColumn, useDerived, useSignal, type MenuEntry } from '@wisp/ui';
import { listFace, shownLoaded } from '../model/list-face.ts';
import type { EntityKey } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { flatOpen, flatten, foldedKeys, itemKey, sectionGroups, taskKeys, type Item } from '../model/flat.ts';
import { freshForLater, pickOf, type Entry, type SectionId } from '../model/sections.ts';
import { createPull } from '../model/pull.ts';
import { anyShowsDone } from '../model/row.ts';
import { useShell } from '../shell.ts';
import type { SessionRow } from '../types.ts';
import { buildEnv } from './build-env.ts';
import { Env, useEnv, type ListEnv } from './env.ts';
import { revealIn } from './reveal.ts';
import { Slot, hasExtensions } from './Slot.tsx';
import { TaskRow } from './TaskRow.tsx';
import '../i18n/lazy.ts';

const DeleteDialog = lazy(() => import('./Dialogs.tsx').then((m) => ({ default: m.DeleteDialog })));
const loadOther = (): Promise<typeof import('./OtherRows.tsx')> => import('./OtherRows.tsx');
const GroupRow = lazy(() => loadOther().then((m) => ({ default: m.GroupRow })));
const PlanRow = lazy(() => loadOther().then((m) => ({ default: m.PlanRow })));
const ProjectGroupHead = lazy(() => loadOther().then((m) => ({ default: m.ProjectGroupHead })));

/** px of a row not measured yet: three lines (title, what it's doing, where it runs) */
export const ROW_ESTIMATE = 58;

export function TaskList(props: ExtensionProps): JSX.Element {
  const env = buildEnv(useShell(), props.client);
  // the list's card, lent while the list shows: the phone's Crew section nests a member's jobs with it (v1 placeCards)
  onCleanup(
    env.shell.taskCards?.provide((key) => (
      <Env.Provider value={env}>
        <TaskRow k={key as EntityKey} />
      </Env.Provider>
    )) ?? (() => {}),
  );
  return (
    <Env.Provider value={env}>
      <ListBody />
    </Env.Provider>
  );
}

function ListBody(): JSX.Element {
  const env = useEnv();
  const t = env.shell.t;
  const sections = env.sections;
  const view = useSignal(env.model.view.value);
  // a crew member picked (their page, or one of their tasks open): the list holds only their jobs (v1 crew.js inPick), with v1's empty line
  const nav = useSignal(env.shell.nav);
  const members = env.crewMembers;
  // the member's bare id: the page is keyed `<peer>:<id>`, while a member's row and a task's `crew.id` carry the bare
  // one (keyed, the list held none of their jobs and its empty line read "No tasks for yet.")
  const picked = createMemo(() => {
    // the pick, not the page: it stays while one of their tasks is open
    const pick = nav().pick;
    if (pick === undefined) return undefined;
    const id = String(pick);
    return id.slice(id.indexOf(':') + 1);
  });
  createEffect(() => env.model.setCrew(picked()));
  // one computer shown (the phone's Tasks title, the sidebar's computer selector): its empty list names it and offers
  // the rest, so an empty Studio never reads as "you have no tasks" (owner 2026-12-03: which computer is shown must be clear)
  const computerOn = useSignal(env.shell.computerFilter?.value ?? (() => 'all'));
  const peers = useSignal(env.client.peers.list());
  const shownComputer = (): string | undefined => {
    const c = computerOn();
    return c !== 'all' && peers().length > 1 && peers().includes(c as never) ? c : undefined;
  };
  const emptyTitle = (): string => {
    const who = picked();
    if (who !== undefined) {
      const name = members().find((m) => m.id === who)?.name;
      return name ? t('shell-list.empty.crew', { name }) : t('shell-list.empty.all');
    }
    if (view().filter !== 'all') return t('shell-list.empty.project');
    const c = shownComputer();
    return c ? t('shell-list.empty.computer', { name: env.client.peers.name(c as never) || c }) : t('shell-list.empty.all');
  };
  const toggled = createMemo(() => new Set(view().toggled));
  // the crew's section (a narrow browser, where there's no rail): a plugin fills shell.list:crew. The phone apps draw
  // none: their crew's jobs stay in the sections with the member's face, as the desktop's list shows them (owner,
  // 2026-12-03)
  const crew = hasExtensions('shell.list:crew');
  const crewInList = (): boolean => crew() && !env.shell.platform.phone;
  // a member's jobs for other tasks sit under the member, not in the sections (v1 crew.js): in the browser's Crew
  // section, or side by side in the face's card beside the rail. The phone apps draw neither, at any width: a phone in
  // landscape (900 px and wider) lays out split but has no rail, so nesting there lost a crew member's jobs (2026-12-04)
  const railCard = hasExtensions('shell.rail:card');
  createEffect(() => env.model.setNest(env.shell.platform.phone ? false : env.split() ? railCard() : crewInList()));
  // several projects picked: each section's rows grouped by project (none while a crew member is picked)
  const projects = useSignal(env.model.projects);
  const byProject = createMemo(() => {
    const known = new Set(projects().map((p) => p.id));
    return picked() === undefined ? pickOf(view().filter).filter((id) => known.has(id)) : [];
  });
  // the open task matters only beside the list (split: a folded section keeps its row); on a phone it changes nothing
  // here, so a tap doesn't re-flatten 4,000 tasks and re-plan the list behind the task page (F-phone-8)
  const open = createMemo(() => (env.split() ? env.open() : undefined));
  // the open task changes the rows only where a folded section keeps its row: j / k through the open sections leave the
  // list as it is (perf r1 #7: every step re-flattened 5,000 tasks and the list re-planned and re-measured them all)
  const folded = createMemo(() => foldedKeys(sections(), toggled()));
  const openRow = createMemo(() => (env.split() ? flatOpen(open(), folded()) : undefined));
  const expanded = useSignal(env.model.expanded);
  const items = createMemo(() =>
    flatten(sections(), { toggled: toggled(), open: openRow(), split: env.split(), crew: !env.split() && crewInList(), byProject: byProject(), expanded: expanded() }),
  );
  const groups = createMemo(() => sectionGroups(items()));
  // the order the list shows (its filters, folds and sort): a phone's task page steps through it (Next task, the head's
  // swipe) and the selection's Select all picks it (ADR-0065 step 13)
  createEffect(() => env.shell.listOrder?.publish(taskKeys(items())));
  // on touch, Mark done keeps a column of its own only while some row on the list shows it (v1 feed.js has-quick)
  const doneColumn = createMemo(() => !env.swipes && anyShowsDone(shownRows(items()), (k) => ({ split: env.split(), open: env.split() ? false : env.isOpen(k as EntityKey), swipes: env.swipes, here: '', agents: EMPTY_AGENTS })));
  const plugins = useSignal(env.shell.extensions('shell.row:menu'));
  // the row menu's code (its sections, words and what plugins attach) loads after the first screen draws, or as a row
  // is pressed before that (with the kit's menu machine, which loads then too): the list draws without it (ADR-0185 §2)
  const [rowMenu, setRowMenu] = createSignal<typeof import('./row-menu.ts')>();
  const loadMenu = (): void => void import('./row-menu.ts').then(setRowMenu);
  if (env.shell.afterFirstScreen) env.shell.afterFirstScreen(loadMenu);
  else loadMenu();
  createEffect(() => {
    if (env.menuFor() !== undefined && !rowMenu()) loadMenu();
  });
  const menu = useDerived<MenuEntry[]>(() => rowMenu()?.menuFor(env, plugins()) ?? []);
  // the shown computers' list topics landed (this run, or saved whole at the last): an empty list is then really empty;
  // All waits for each online computer too, which the phone starts watching only then (R2-05)
  const landed = new Map<string, () => boolean>();
  const loadedOf = (p: string): boolean => {
    let r = landed.get(p);
    if (!r) landed.set(p, (r = env.client.entities.loaded(p as never, 'list' as never)));
    return r();
  };
  const loaded = useDerived(() =>
    shownLoaded({ computer: computerOn(), home: env.client.home, peers: peers(), online: (p) => env.client.peers.status(p as never)().kind === 'online', loaded: loadedOf }),
  );
  const refresh = pullRefresh(env, t);
  const box: { el?: HTMLElement } = {};
  // the keyboard's task (j / k, the palette, a link) scrolls its row into view; a row the pointer picked is on screen
  // already, so the list stays still (owner 2026-12-12: clicking a task you can see must not scroll the list)
  createEffect(
    on(
      env.selected,
      (k) => {
        const byPointer = env.pressed.key === k;
        env.pressed.key = undefined;
        if (k !== undefined && !byPointer && box.el) revealIn(box.el, items(), k, ROW_ESTIMATE);
      },
      { defer: true },
    ),
  );
  return (
    <Stack gap="2" grow part="list.sidebar">
      <Slot input="shell.list:top" layout="stack" />
      <Show
        when={items().length > 0}
        fallback={
          // still coming: the shape of rows, not "No tasks yet" (QA round 2 #12)
          <Show when={listFace(0, loaded()) === 'loading'} fallback={
              <EmptyState
                icon="spark"
                compact
                title={emptyTitle()}
                part="list.empty"
                {...(shownComputer() && picked() === undefined && {
                  action: (
                    <Button variant="secondary" size="sm" part="list.empty.all-computers" onClick={() => env.shell.computerFilter?.set('all')}>
                      {t('shell-list.empty.allComputers')}
                    </Button>
                  ),
                })}
              />
            }
          >
            <Stack gap="7" part="list.loading">
              <For each={[0, 1, 2, 3, 4, 5]}>
                {() => (
                  <Stack gap="3">
                    <Skeleton width="2/3" />
                    <Skeleton width="1/2" />
                  </Stack>
                )}
              </For>
            </Stack>
          </Show>
        }
      >
        <ContextMenu
          items={menu()}
          onSelect={(v) => rowMenu()?.pick(env, v, plugins())}
          onWarm={loadMenu}
          // the phone apps: Select first in a row's long-press menu enters the list's selection mode with that row
          {...(env.swipes && env.shell.listSelect && { onSelectMode: () => env.shell.listSelect?.start(env.menuFor()) })}
          part="list.menu"
        >
          <VirtualList
            ref={(el) => (box.el = el)}
            items={items()}
            key={itemKey}
            estimate={ROW_ESTIMATE}
            overscan={8}
            grow
            aria-label={t('shell-list.list.label')}
            part={'list.rows feed' as `${string}.${string}`}
            current={(it) => env.split() && env.isOpen(itemKey(it) as EntityKey)}
            vars={feedDoneColumn(doneColumn())}
            gapBefore={(i) =>
              isTaskItem(items()[i]) && isTaskItem(items()[i - 1])
                ? true
                : (items()[i]?.t === 'slot' && i > 0 && isTaskItem(items()[i - 1])) || (i > 0 && items()[i - 1]?.t === 'slot')
                  ? 'section'
                  : false
            }
            // each section a box from its heading to its last row (v1 #secNeeds, …): parity measures it, spells style it
            groups={groups()}
            refresh={refresh}
          >
            {(item) => <ItemView item={item()} />}
          </VirtualList>
        </ContextMenu>
      </Show>
      <Show when={env.deleting()}>
        <DeleteDialog />
      </Show>
    </Stack>
  );
}

/** The task rows the list shows (a task, a group's open runs): the ones that may carry Mark done. */
function* shownRows(items: readonly Item[]): Generator<{ readonly key: string; readonly s: SessionRow }> {
  const runs = new Map<string, SessionRow>();
  for (const it of items) {
    if (it.t !== 'entry') continue;
    if (it.entry.kind === 'task') yield it.entry;
    else if (it.entry.kind === 'group') for (const r of it.entry.runs) runs.set(r.key, r.s);
  }
  for (const it of items) {
    if (it.t !== 'run') continue;
    const s = runs.get(it.key);
    if (s) yield { key: it.key, s };
  }
}

const EMPTY_AGENTS = new Map();

/** A task's row (its FeedItem): two in a row are 2px apart (v1 .f-list gap), a heading and a row are not. */
const isTaskItem = (it: Item | undefined): boolean => it?.t === 'entry' && it.entry.kind === 'task';

function ItemView(props: { readonly item: Item }): JSX.Element {
  // itemKey encodes the item variant (h:/g:/p:/r:/s:/x:/j:), so a keyed row's kind never changes after mount;
  // switching once avoids allocating 7 reactive <Match> computations and a sections subscription per visible row.
  const first = untrack(() => props.item);
  switch (first.t) {
    case 'head': {
      const h = (): Extract<Item, { t: 'head' }> => props.item as Extract<Item, { t: 'head' }>;
      return <SectionHead id={h().id} count={h().count} open={h().open} />;
    }
    case 'entry': {
      const sec = (): SectionId | undefined => (props.item as Extract<Item, { t: 'entry' }>).section;
      switch (first.entry.kind) {
        case 'task': {
          // its subagents' count reads the item again: a new delegate re-flattens and this row keeps its place
          const subs = (): number => {
            const e = (props.item as Extract<Item, { t: 'entry' }>).entry;
            return e.kind === 'task' ? (e.subs?.length ?? 0) : 0;
          };
          return <TaskRow k={first.entry.key} section={sec()} subs={subs()} />;
        }
        case 'group':
          return <GroupRow entry={(props.item as Extract<Item, { t: 'entry' }>).entry as Extract<Extract<Item, { t: 'entry' }>['entry'], { kind: 'group' }>} section={sec()} />;
        case 'plan':
          return <PlanRow plan={((props.item as Extract<Item, { t: 'entry' }>).entry as Extract<Extract<Item, { t: 'entry' }>['entry'], { kind: 'plan' }>).plan} section={sec()} />;
      }
      return null;
    }
    case 'run':
    case 'sub':
      return <TaskRow k={first.key} nested={first.t} />;
    case 'slot':
      return <Slot input="shell.list:crew" layout="stack" />;
    case 'proj':
      return <ProjectGroupHead id={first.id} />;
  }
}

/** A section's heading: folds it, with its count, and For later's "2 new" from the crew. */
function SectionHead(props: { readonly id: SectionId; readonly count: number; readonly open: boolean; readonly entries?: readonly Entry[] }): JSX.Element {
  const env = useEnv();
  const t = env.shell.t;
  const fresh = (): number => (props.id === 'forLater' ? freshForLater(props.entries ?? env.sections()[props.id]) : 0);
  return (
    <FoldHead
      part={`list.section.${props.id} section.heading`}
      title={t(`shell-list.section.${props.id}`)}
      count={props.count}
      open={props.open}
      onToggle={() => env.model.toggleSection(props.id)}
      {...(fresh() ? { badge: t('shell-list.section.new', { n: fresh() }) } : {})}
    />
  );
}

/** Pull to refresh (the phone apps): every computer reconnects now, skipping its backoff (ADR-0065 §4); the pull
 *  spins from the pull until the reconnect settles (model/pull.ts). Its twins: the me menu's Reconnect and the offline bar's Retry. */
function pullRefresh(env: ListEnv, t: (key: string) => string): { readonly onRefresh: () => void; readonly refreshing: boolean; readonly label: string } | undefined {
  if (!env.swipes) return undefined;
  const peers = env.client.peers;
  const connecting = useSignal(() => peers.list()().some((p) => peers.status(p)().kind === 'connecting'));
  const pull = createPull(connecting, () => peers.reconnect(), (ms, run) => env.client.scope.timeout(ms, run));
  return {
    onRefresh: pull.pull,
    get refreshing() {
      return pull.refreshing();
    },
    label: t('kit.gesture.reconnect'),
  };
}
