// Fallback task list when wisp.shell-list is not active: lazy-loaded so the first screen never bundles TaskCard
// or the fallback's commands when shell-list fills `shell.sidebar:list`.
import { For, Show, createMemo, createSignal, onCleanup, untrack, type JSX } from 'solid-js';
import { ownerOf, type EntityKey } from '@wisp/client';
import { EmptyState, Feed, FeedSection, PickStrip, TaskCard, useSignal } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { SESSION, type SessionRow } from '../rows.ts';
import { usePluginClient } from '../slot.tsx';
import { routeOf, routeTip } from './auto.ts';
import { forLater, isSaved, markRead, setState } from './commands.ts';
import { defaultModelName, runModelWord } from './default-models.ts';
import { harnessOf } from './harness.ts';
import { parsePick, pickHas, pickOnly, pickRemove, pickValue, pickedProjects } from './project-pick.ts';
import { useProjects } from './projects.ts';
import { SECTIONS, crewOf, goalOf, longTime, overlapOf, projectOfRow, sectionOf, sessionKey, shortAgo, statusOf, taskProject, type SectionId } from './rows-view.ts';
import { rowSlots } from './slots.tsx';
import { useSessionEach } from './Sidebar.tsx';

interface CrewRow {
  readonly id: string;
  readonly name: string;
}

function knownPick(value: string, projects: readonly { readonly id: string }[]): string[] {
  return parsePick(value, projects.length > 0 ? projects.map((p) => p.id) : undefined);
}

/** The strip over the list while several projects are picked (project-pick.ts): each a chip with its ×, then
 *  Only <first> and All projects. Lazy-loaded so PickStrip stays off the first screen. */
export function PickStripView(props: { readonly filter: () => string; readonly setFilter: (v: string) => void }): JSX.Element {
  const shell = useShell();
  const projects = useProjects(shell, usePluginClient('shell').home).list;
  const picked = createMemo(() => pickedProjects(knownPick(props.filter(), projects()), projects()));
  return (
    <Show when={picked().length > 1}>
      <PickStrip
        label={shell.t('shell.pick.strip')}
        chips={picked().map((p) => ({ id: p.id, name: p.name, color: p.color || 'slate', title: p.path, removeLabel: shell.t('shell.pick.leave', { name: p.name }) }))}
        onRemove={(id) => props.setFilter(pickValue(pickRemove(picked().map((p) => p.id), id)))}
        only={{ label: shell.t('shell.pick.only', { name: picked()[0]?.name ?? '' }), onClick: () => props.setFilter(pickValue(pickOnly(picked()[0]?.id ?? 'all'))) }}
        all={{ label: shell.t('shell.side.all'), onClick: () => props.setFilter('all') }}
      />
    </Show>
  );
}

export default function SidebarList(props: { readonly onNew: () => void; readonly homeOn: boolean; readonly filter: () => string }): JSX.Element {
  const shell = useShell();
  const eachSession = useSessionEach();
  const sessions = createMemo(() => {
    const out: SessionRow[] = [];
    eachSession()((s) => out.push(s));
    return out;
  });
  const nav = useSignal(shell.nav);
  const [now, setNow] = createSignal(Date.now());
  const id = setInterval(() => setNow(Date.now()), 30_000);
  onCleanup(() => clearInterval(id));
  const [folded, setFolded] = createSignal<ReadonlySet<SectionId>>(new Set());
  const harnesses = useSignal(shell.harnesses());
  const selected = useSignal(() => shell.selection.get());
  const open = createMemo(() => {
    const m = nav().main;
    return m.kind === 'task' ? m.id : undefined;
  });
  const titleOf = (id: string): string => sessions().find((s) => s.id === id)?.title ?? '';
  const projects = useProjects(shell, usePluginClient('shell').home).list;
  const crew = useSignal(shell.client.entities.list<CrewRow>('crew_member'));
  const picked = createMemo(() => {
    const pick = nav().pick;
    if (pick === undefined) return undefined;
    const id = String(pick);
    const bare = id.slice(id.indexOf(':') + 1);
    return crew().find((c) => c.id === id || c.id === bare);
  });
  const bySection = createMemo(() => {
    const out = new Map<SectionId, SessionRow[]>();
    const who = picked()?.id;
    const ids = knownPick(props.filter(), projects());
    const shown = sessions().filter((s) => pickHas(ids, projectOfRow(s, projects())?.id) && (!who || crewOf(s) === who));
    for (const s of shown.sort((a, b) => b.updated_at - a.updated_at)) {
      const k = sectionOf(s);
      const list = out.get(k);
      if (list) list.push(s);
      else out.set(k, [s]);
    }
    return out;
  });
  const toggle = (id: SectionId): void => {
    const next = new Set(folded());
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setFolded(next);
  };
  return (
    <>
      <Feed>
        <For each={SECTIONS.filter((id) => (bySection().get(id)?.length ?? 0) > 0)}>
          {(id) => (
            <FeedSection id={id} name={shell.t(`shell.section.${id}`)} count={bySection().get(id)?.length ?? 0} collapsed={folded().has(id)} onToggle={() => toggle(id)}>
              <For each={bySection().get(id) ?? []}>
                {(s) => {
                  const h = harnesses().some((x) => x.id === s.agent) ? harnessOf(harnesses(), s.agent) : undefined;
                  const where = shell.t('shell.card.thisComputer');
                  const goal = goalOf(s, shell.t);
                  const overlap = overlapOf(s, titleOf, shell.t);
                  const route = routeOf(s.body);
                  return (
                    <TaskCard
                      slots={rowSlots(s.id, () => s as never)}
                      id={s.id}
                      title={s.title}
                      sub={s.summary.live || s.summary.preview}
                      color={taskProject(s, projects()).color}
                      project={taskProject(s, projects()).name || undefined}
                      unread={s.unread}
                      open={open() === s.id}
                      selected={selected() === s.id}
                      done={s.state === 'done'}
                      status={statusOf(s, shell.t)}
                      {...(goal && { goal })}
                      {...(overlap && { overlap })}
                      {...(h && {
                        run: {
                          harness: h.name,
                          where,
                          title: route
                            ? routeTip(route, shell.t)
                            : shell.t('shell.card.runTitle', {
                                harness: h.name,
                                model: runModelWord(String(s.summary.model || ''), defaultModelName(shell.client, ownerOf(sessionKey(untrack(shell.client.entities.keys(SESSION)), s.id) as EntityKey), s.agent, String(s.summary.cwd ?? '') || undefined), shell.t('shell.task.defaultModel')),
                                where,
                              }),
                          routed: !!route,
                          ...(h.logo && { logo: h.logo }),
                        },
                      })}
                      time={shortAgo(s.updated_at, now())}
                      timeTitle={longTime(s.updated_at)}
                      laterLabel={shell.t('shell.card.later')}
                      laterOn={isSaved(s.summary['forLater'])}
                      onDone={() => void shell.client.commands.run(setState, { id: s.id, state: 'done' }).catch(() => undefined)}
                      onLater={() => void shell.client.commands.run(forLater, { id: s.id, forLater: !isSaved(s.summary['forLater']) }).catch(() => undefined)}
                      doneLabel={shell.t('shell.card.done')}
                      onOpen={() => {
                        shell.selection.set(s.id);
                        if (s.unread) void shell.client.commands.run(markRead, { id: s.id, unread: false }).catch(() => undefined);
                        shell.navigate({ t: 'openTask', id: sessionKey(untrack(shell.client.entities.keys(SESSION)), s.id) as never });
                      }}
                    />
                  );
                }}
              </For>
            </FeedSection>
          )}
        </For>
      </Feed>
      <Show when={picked() && bySection().size === 0}>
        <EmptyState title={shell.t('shell.crew.none', { name: picked()?.name ?? '' })} compact part="sidebar.crew.none" />
      </Show>
    </>
  );
}
