// The sidebar as v1 shows it (web/js/features/split.js, feed.js): its head (the brand, Search, the
// avatar, the sidebar button and the project chips), New task and My Stuff, then the list in its
// sections (Needs you, Working, Done), each task a row (the kit's TaskCard). The crew rail beside it.
// Opening a row navigates at once (design/feedback.md); Mark done is optimistic through the command.

import { Show, createMemo, onCleanup, type JSX } from 'solid-js';
import { computed, type Json } from '@wisp/client';
import { listShown } from './pane-widths.ts';
import { openSwitcher } from './project-switch.ts';
import { projectMenu } from './project-menu.ts';
import { computerName, computersNow, openComputers } from './runon-switch.ts';
import { ALL_COMPUTERS, hasComputerFilter, inComputer, knownComputer } from './computer-filter.ts';
import { parsePick, pickLabel, pickOnly, pickRemove, pickValue, pickedProjects } from './project-pick.ts';
import { displayCombo } from '../keys.ts';
import { CrewRail, PickStrip, SidebarHead, Skeleton, SplitTop, Stack, useSignal, type MenuEntry, type ProjectChip, type RailMember, type SidebarHeadProps } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { SESSION, type SessionRow } from '../rows.ts';
import { useHeadSlots } from './slots.tsx';
import { crewOf, flatRow, needsYou, projectOfRow } from './rows-view.ts';
import { useProjects } from './projects.ts';
import { meOf, type PeerDoc, type StatusDoc } from './me.ts';
import { Slot, useExtensions, usePluginClient } from '../slot.tsx';

interface CrewRow {
  readonly id: string;
  readonly name: string;
  readonly avatar?: string;
  readonly color?: string;
  /** when they joined: the rail shows them in joining order (v1's crew list), whatever order rows arrive in (B28) */
  readonly createdAt?: number;
}

export function useSessionEach(): () => (fn: (s: SessionRow) => void) => void {
  const shell = useShell();
  const all = useSignal(shell.client.entities.list<SessionRow>(SESSION));
  const keys = useSignal(shell.client.entities.keys(SESSION));
  const peers = useSignal(shell.client.peers.list());
  const filter = useSignal(shell.computerFilter?.value ?? (() => ALL_COMPUTERS));
  return () => {
    const rows = all();
    const on = knownComputer(filter(), peers());
    if (on === ALL_COMPUTERS) {
      return (fn) => {
        for (const s of rows) if (!s.archived) fn(s);
      };
    }
    const ks = keys();
    return (fn) => {
      for (const k of ks) {
        if (!inComputer(on, k)) continue;
        const s = shell.client.entities.peek<SessionRow>(SESSION, k) as SessionRow | undefined;
        if (s && !s.archived) fn(s);
      }
    };
  };
}

const EMPTY_SET: ReadonlySet<string> = new Set();

export function Rail(): JSX.Element {
  const shell = useShell();
  const crew = useSignal(shell.client.entities.list<CrewRow>('crew_member'));
  const eachSession = useSessionEach();
  // who has a job running: their face gets a ring (ADR-0142); skip scanning 5k sessions when no crew members exist
  const busy = createMemo(
    () => {
      if (crew().length === 0) return EMPTY_SET;
      const out = new Set<string>();
      eachSession()((s) => {
        if (s.state !== 'running') return;
        const c = crewOf(s);
        if (c !== undefined) out.add(c);
      });
      return out;
    },
    undefined,
    { equals: (a, b) => a.size === b.size && [...a].every((x) => b.has(x)) },
  );
  // the crew host keeps a member in its row's body
  const members = createMemo<RailMember[]>(() =>
    crew()
      .map((r) => flatRow<CrewRow>(r))
      .toSorted((a, b) => (a.createdAt || 0) - (b.createdAt || 0) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))
      .map((c) => ({ id: c.id, name: c.name, avatar: c.avatar ?? '', color: c.color ?? 'violet', live: busy().has(c.id) })),
  );
  const nav = useSignal(shell.nav);
  const cardExt = useExtensions('shell.rail:card');
  return (
    <CrewRail
      label={shell.t('shell.rail.label')}
      allLabel={shell.t('shell.rail.all')}
      orgLabel={shell.t('shell.rail.org')}
      addLabel={shell.t('shell.rail.add')}
      // the pick stays while one of their tasks is open (nav's pick), so the face stays on and All off
      allOn={nav().pick === undefined}
      orgOn={nav().main.kind === 'view' && String((nav().main as { id?: unknown }).id) === 'crew.org'}
      pickedId={nav().pick === undefined ? undefined : String(nav().pick)}
      members={members()}
      // All: a member's page goes Home with the pick; a task that's open stays open (v1 crew.js pickAll)
      onAll={() => shell.navigate(nav().main.kind === 'task' ? { t: 'unpick' } : { t: 'home' })}
      onMember={(id) => shell.navigate({ t: 'openCrew', id: id as never })}
      onOrg={() => shell.navigate({ t: 'openView', id: 'crew.org' as never, params: null as Json })}
      // wisp.crew's editor (an overlay view; without that plugin, navigation drops it)
      onAdd={() => shell.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'crew.editor' as never, params: {} } })}
      // a face's card (v1 .cl-card), filled by whoever answers shell.rail:card (wisp.crew); none: no card
      {...(cardExt().length > 0 && {
        card: (id: string) => <Slot input="shell.rail:card" id={id} layout="contents" />,
        cardLabel: (id: string) => shell.t('shell.rail.cardLabel', { name: members().find((m) => m.id === id)?.name ?? '' }),
      })}
    />
  );
}

/** The head's project chips (All, then each project in your order) with their need-you counts, and the pick: the
 *  browser's head and the phone apps' chip row under the Tasks bar share them. */
export function useHeadChips(filter: () => string) {
  const shell = useShell();
  const eachSession = useSessionEach();
  const pc = usePluginClient('shell');
  const { list: projects, reorder } = useProjects(shell, pc.home);
  const needLabel = (n: number): string => shell.t(n === 1 ? 'shell.side.need.one' : 'shell.side.need.other', { count: n });
  // single O(N) pass over sessions (was O(P² × N) on every streaming token) + shallow chip equality
  const chips = createMemo<ProjectChip[]>(
    () => {
      const ps = projects();
      let all = 0;
      const byProj = new Map<string, number>();
      eachSession()((s) => {
        if (!needsYou(s)) return;
        all++;
        const pid = projectOfRow(s, ps)?.id;
        if (pid !== undefined) byProj.set(pid, (byProj.get(pid) ?? 0) + 1);
      });
      return [
        { id: 'all', name: shell.t('shell.side.allChip'), title: shell.t('shell.side.all'), need: all, needLabel: needLabel(all) },
        ...ps.map((p) => {
          const n = byProj.get(p.id) ?? 0;
          return { id: p.id, name: p.name, title: p.path, color: p.color || 'slate', need: n, needLabel: needLabel(n) };
        }),
      ];
    },
    [],
    {
      equals: (a, b) =>
        a.length === b.length &&
        a.every((x, i) => {
          const y = b[i];
          return y !== undefined && x.id === y.id && x.name === y.name && x.title === y.title && x.color === y.color && x.need === y.need;
        }),
    },
  );
  // several projects picked: the button names them, their need-you counts summed, the tip listing each
  const pickIds = createMemo(() => knownPick(filter(), projects()));
  const pick = createMemo(() => {
    const ids = pickIds();
    if (ids.length < 2) return undefined;
    const picked = pickedProjects(ids, projects());
    const need = chips()
      .filter((c) => ids.includes(c.id))
      .reduce((n, c) => n + c.need, 0);
    return { colors: picked.map((p) => p.color || 'slate'), label: pickLabel(picked, shell.t), tip: picked.map((p) => p.name).join('\n'), need, needLabel: needLabel(need) };
  });
  const on = (): string => pickIds()[0] ?? 'all';
  return { chips, pick, pickIds, on, reorder, projects };
}

/** You on the grid and the me menu (v1 #meMenu): the browser's head and the phone apps' Tasks bar share it. */
export function useAccount() {
  const shell = useShell();
  const pc = usePluginClient('shell');
  // you on the grid (v1 split.js meInfo): wisp.machines' rows, on its topic while the head shows
  const meScope = pc.scope.child('sidebar-me');
  onCleanup(() => meScope.dispose());
  pc.watch(pc.home, 'machines' as never, meScope);
  const peers = useSignal(shell.client.entities.list<PeerDoc>('machines_peer'));
  const statuses = useSignal(shell.client.entities.list<StatusDoc>('machines_status'));
  const me = createMemo(() => meOf(peers(), statuses()));
  const nav = useSignal(shell.nav);
  // the theme as it is now, tracked (audit A F6: read bare, the menu kept the label of the theme it opened with)
  const theme = useSignal(shell.theme.resolved);
  // plugins' links (docs/ux/2026-11-18-grid.md #9: a cloud wisp's way back to its grid), those offered now
  const links = useSignal(
    computed(() =>
      (shell.accountLinks?.()() ?? []).flatMap((l) => {
        const href = l.href(l.client);
        return href ? [{ id: l.id, href, label: l.label({ phone: shell.platform.phone === true }), icon: l.icon, ...(l.hint && { hint: l.hint() }) }] : [];
      }),
    ),
  );
  const sheet = (pane: string | undefined): void => shell.navigate({ t: 'openOverlay', overlay: { kind: 'viewer', id: 'shell-settings.sheet' as never, params: pane === undefined ? {} : { pane } } });
  // v1 #meMenu: you first, then Machines, Automations and Settings (the theme after, v2's). On a grid box, the grid's
  // link stands where "sign in to a grid" would: that wisp is on one already.
  const meRow = (): MenuEntry[] =>
    me().state === 'out' && links().length > 0
      ? []
      : [{ value: 'me', label: me().who || shell.t(shell.platform.phone ? 'shell.me.cloud' : 'shell.me.grid'), hint: me().state === 'out' ? shell.t('shell.me.out') : me().sub, icon: 'user', part: 'topbar.me' }];
  const items = (): MenuEntry[] => [
    ...meRow(),
    ...links().map((l): MenuEntry => ({ value: `link:${l.id}`, label: l.label, icon: l.icon, ...(l.hint !== undefined && { hint: l.hint }) })),
    { kind: 'separator' },
    // not in the phone apps: their Computers tab is where computers are, and this dialog listed the launched computer's
    // own machines (its Studio "Off" beside the phone's Studio "Online"), a second list of computers under another name
    ...(shell.platform.phone ? [] : [{ value: 'machines', label: shell.t('shell.account.machines'), icon: 'server' } as MenuEntry]),
    { value: 'automations', label: shell.t('shell.account.automations'), icon: 'bolt' },
    // quick access to Usage (owner, 2026-11-27): Settings opened on its Usage pane
    { value: 'usage', label: shell.t('shell.account.usage'), icon: 'stats' },
    { value: 'settings', label: shell.t('shell.account.settings'), icon: 'settings', part: 'topbar.settings' },
    { kind: 'separator' },
    { value: 'theme', label: shell.t(theme() === 'dark' ? 'shell.cmd.theme.light' : 'shell.cmd.theme.dark'), icon: theme() === 'dark' ? 'sun' : 'moon' },
  ];
  // v1 meBtn's title: "<you> · Machines, Automations and Settings"
  // the phone apps have no Machines here (their Computers tab is), and say wisp Cloud for the grid (R3-10)
  const label = (): string => {
    const phone = shell.platform.phone === true;
    if (me().who) return shell.t(phone ? 'shell.me.titlePhone' : 'shell.me.title', { who: me().who });
    return shell.t(phone ? 'shell.side.accountPhone' : 'shell.side.account');
  };
  const onSelect = (v: string): void => {
    const href = me().href;
    // signed in: the grid's account page; signed out (or never): Settings → Cloud, to sign in
    if (v === 'me') return href && me().state !== 'out' ? shell.platform.openExternal(href) : sheet('cloud');
    const link = v.startsWith('link:') ? links().find((l) => `link:${l.id}` === v) : undefined;
    if (link) return shell.platform.openExternal(link.href);
    if (v === 'theme') void shell.theme.set(theme() === 'dark' ? 'light' : 'dark');
    // v1 #machinesBtn → openMachines: the Machines dialog (wisp.machines' overlay view); This computer is in Settings
    else if (v === 'machines') shell.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'machines.dialog' as never, params: {} as Json } });
    // Settings on a phone opens on its list, as v1's did; a wider window shows General beside the list
    else sheet(v === 'automations' || v === 'usage' ? v : nav().layout === 'stack' ? undefined : 'general');
  };
  return { me, items, label, onSelect };
}

/** The project the list shows (All is 'all'): the chips set it, the list follows. */
export function Head(props: { readonly filter: () => string; readonly setFilter: (id: string) => void }): JSX.Element {
  const shell = useShell();
  const { chips, pick, on, reorder, projects } = useHeadChips(props.filter);
  const account = useAccount();
  const me = account.me;
  const slots = useHeadSlots();
  const nav = useSignal(shell.nav);
  const homeOn = (): boolean => nav().main.kind === 'home';
  const listSet = useSignal(() => shell.sidebar.open() !== false);
  // shown, as the frame shows it: the side panel takes the list's place in a window under 1180 (pane-widths listShown)
  const listOpen = (): boolean => listShown(listSet(), nav().layout === 'split' && nav().main.kind !== 'home' && nav().side.kind !== 'none', window.innerWidth);
  // the computer filter beside the project's (owner, 2026-11-27): All computers or one, from two computers on
  const computers = useSignal(() => computersNow(shell));
  const computerOn = useSignal(() => knownComputer(shell.computerFilter?.value(), computersNow(shell)));
  const computer = (): SidebarHeadProps['computer'] => {
    if (!hasComputerFilter(computers())) return undefined;
    const on = computerOn();
    const label = on === ALL_COMPUTERS ? shell.t('shell.phone.allComputers') : computerName(shell, on);
    return { label, colors: [], icon: on === ALL_COMPUTERS ? 'server' : on === shell.client.home() ? 'laptop' : 'server', title: shell.t('shell.computers.title'), ariaLabel: shell.t('shell.computers.aria', { name: label }), onOpen: () => openComputers(shell) };
  };
  return (
    <SidebarHead
      computer={computer()}
      homeOn={homeOn()}
      slots={slots()}
      brandLabel={shell.t('shell.brand')}
      searchLabel={shell.t('shell.side.search')}
      viewLabel={shell.t(listOpen() ? 'shell.side.view' : 'shell.side.show')}
      viewPressed={listOpen()}
      manageLabel={shell.t('shell.side.manage')}
      chips={chips()}
      on={on()}
      {...((pk) => (pk ? { pick: pk } : {}))(pick())}
      onBrand={() => shell.navigate({ t: 'home' })}
      onSearch={() => shell.palette.open()}
      onView={() => shell.sidebar.toggle()}
      onChip={(id) => props.setFilter(id)}
      onSwitch={() => openSwitcher(shell)}
      switchLabel={`${shell.t('shell.projects.switch')} (${displayCombo('mod+p', shell.platform.apple).join('')})`}
      onReorder={reorder}
      // one project on: a right-click on the selector edits or removes it (v1 #663)
      projectMenu={((p) => (p ? ((m) => ({ items: m.items, onSelect: m.select }))(projectMenu(shell, p)) : undefined))(projects().find((p) => p.id === on()))}
      accountAct={{ menu: { items: account.items(), onSelect: account.onSelect } }}
      accountLabel={account.label()}
      {...(me().initial !== undefined && { me: { initial: me().initial as string, state: me().state, ...(me().avatar !== undefined && { avatar: me().avatar as string }) } })}
      // no bare +: Add project…, Manage projects… and Repo history close the switcher "All ▾" opens (docs/ux #11)
    />
  );
}

/** The pick, without ids of projects no longer there (once the projects have loaded). */
function knownPick(value: string, projects: readonly { readonly id: string }[]): string[] {
  return parsePick(value, projects.length > 0 ? projects.map((p) => p.id) : undefined);
}

/** The strip over the list while several projects are picked (project-pick.ts): each a chip with its ×, then
 *  Only <first> and All projects. Shown over any list (the frame's or shell-list's). */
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

/** v1 .split-top: New task and My Stuff, over whichever list fills `shell.sidebar:list` (the frame's own, or
 *  shell-list's): it's the frame's, so a list plugin never takes New task away (at 600 px it was the only way in). */
export function SidebarTop(props: { readonly onNew: () => void; readonly homeOn: boolean }): JSX.Element {
  const shell = useShell();
  const nav = useSignal(shell.nav);
  return (
    <SplitTop
      newLabel={shell.t('shell.side.new')}
      newTitle={shell.t('shell.side.newTitle')}
      stuffLabel={shell.t('shell.side.stuff')}
      on={props.homeOn}
      stuffOn={(() => {
        const m = nav().main;
        return m.kind === 'view' && String(m.id) === 'stuff.page';
      })()}
      onNew={props.onNew}
      onStuff={() => shell.navigate({ t: 'openView', id: 'stuff.page' as never, params: null as Json })}
    />
  );
}

/** The task list's shape while its code loads (QA round 1 #12: blank under New task for up to a second): a few rows,
 *  each its title and its harness line, where the rows will be. */
export function ListLoading(): JSX.Element {
  return (
    <Stack gap="7" part="sidebar.loading">
      {[0, 1, 2, 3, 4, 5].map(() => (
        <Stack gap="3">
          <Skeleton width="2/3" />
          <Skeleton width="1/2" />
        </Stack>
      ))}
    </Stack>
  );
}
