// The list's state, built once per plugin client and shared by the list, its shortcuts and its
// palette source (they all get the same PluginClient). Server data stays in the entity store; what
// this adds is derived (the sections, memoised in placement.ts) plus one plugin store: the view
// (project filter, folded sections). The shell keeps the recent tasks (⌃Tab) itself.

import { computed, defineCommand, effect, entityKey, homeSetting, signal, untracked, type DeepReadonly, type EntityKey, type PeerId, type PluginClient, type PluginStore, type Readable, type Scope } from '@wisp/client';
import { PROJECT_ORDER, TASK_ORDER, parsePick, pickValue, projectColor, projectList, projectOfRow, taskProjects, type ProjectView } from '@wisp/shell/pure';
import { reordered } from '@wisp/ui/pure';
import { normalizeTaskOrder } from './model/order-read.ts';
import { createPlacement } from './model/placement.ts';
import { peekModel, registerModel } from './model-ref.ts';
import { flatSession, LATER_TOPIC, listPlan } from './model/wire.ts';
import { ALL, isForLater, needsYou, SECTION_IDS, type Filter, type SectionId, type Sections } from './model/sections.ts';
import { KIND, type Agent, type MachineRef, type Plan, type Project, type Row, type Session, type SessionRow } from './types.ts';

export interface ViewState {
  /** a project id, or 'all' (v1 wisp.filter) */
  filter: string;
  /** sections folded or unfolded against their default (v1 wisp.folded, wisp.showDone) */
  toggled: SectionId[];
  [k: string]: string | SectionId[];
}

export interface ListModel {
  readonly view: PluginStore<ViewState>;
  readonly keys: Readable<readonly EntityKey[]>;
  readonly rows: Readable<readonly SessionRow[]>;
  /** the sections under the project filter */
  readonly sections: Readable<Sections>;
  /** every task, no filter: the project counts, the title's (n), the palette */
  readonly everything: Readable<Sections>;
  readonly needsCount: Readable<number>;
  /** in your order (v1 #772, `runtime.projectOrder`) */
  readonly projects: Readable<readonly ProjectView[]>;
  /** drag a project into another place in your order */
  readonly reorderProjects: (id: string, before: string | undefined) => void;
  /** your manual task order (`runtime.taskOrder`) across Needs you, Working, Scheduled and For later */
  readonly taskOrder: Readable<readonly string[]>;
  readonly agents: Readable<ReadonlyMap<string, Row<Agent>>>;
  row(key: EntityKey): Readable<SessionRow | undefined>;
  setFilter(project: string): void;
  /** a crew member picked on the rail: the list holds only its jobs (v1 crew.js inPick); undefined: all */
  setCrew(id: string | undefined): void;
  readonly crew: Readable<string | undefined>;
  /** the phone apps' computer filter (the shell's `computerFilter`): a peer id, or undefined for every computer */
  setComputer(peer: string | undefined): void;
  /** the Crew section nests its members' jobs under them (the stacked list): those jobs leave the sections */
  setNest(on: boolean): void;
  toggleSection(id: SectionId): void;
  /** the leads whose subagents show beneath their row (this window only: a fold, not a setting) */
  readonly expanded: Readable<ReadonlySet<string>>;
  /** show or hide a lead's subagents under its row (its fork pill) */
  toggleSubs(key: string): void;
}

/** A crew job done for another task (delegated, an @mention, a check on it): it lives under its member, not in the
 * list (v1 crew.js FOR_TASK / underMember; wisp.crew's rules/feed.ts holds the same). Check-ins and jobs you sent are
 * tasks like any other. Saved for later stays in that section. */
const FOR_TASK: ReadonlySet<string> = new Set(['delegated', 'mention', 'event']);
export const underMemberOf =
  (members: ReadonlySet<string>) =>
  (s: SessionRow): boolean =>
    !!s.crew && FOR_TASK.has(s.crew.job ?? '') && members.has(s.crew.id) && !isForLater(s);

const isSection = (v: unknown): v is SectionId => typeof v === 'string' && (SECTION_IDS as readonly string[]).includes(v);

function checkView(v: unknown): ViewState | undefined {
  if (!v || typeof v !== 'object') return undefined;
  const o = v as Record<string, unknown>;
  const toggled = o['toggled'];
  if (typeof o['filter'] !== 'string' || !Array.isArray(toggled) || !toggled.every(isSection)) return undefined;
  return { filter: o['filter'], toggled };
}

export function modelOf(client: PluginClient): ListModel {
  const had = peekModel(client);
  if (had) return had;
  const m = createModel(client);
  registerModel(client, m);
  return m;
}

/** `runtime.projectOrder`, saved at once (the chips move as you drop) and rolled back if refused. */
const setOrder = defineCommand<{ peer: PeerId; value: string[] }>({
  id: 'settings.set',
  owner: (a) => a.peer,
  wire: (a) => ({ key: PROJECT_ORDER, value: a.value }),
  optimistic: (_b, a) => [{ e: 'setting', id: entityKey(a.peer, PROJECT_ORDER), op: 'upsert', v: { key: PROJECT_ORDER, value: a.value, locked_by: null } as never }],
});

/** The machines this wisp keeps that have answered, by the peer id the app gives them (their own id). */
export function machinesByPeer(rows: readonly { id: string; body?: { peer?: string | null; name?: string; data?: Record<string, unknown> } }[]): Map<string, MachineRef> {
  const out = new Map<string, MachineRef>();
  for (const r of rows) {
    if (!r.body?.peer) continue;
    // the app names a machine's peer by the machine's own id (apps/web followMachines)
    const at = String(r.id).indexOf(':');
    const id = String(r.id).slice(at + 1);
    // a sandbox says which computer keeps it (its row's peer): a phone showing that computer lists its tasks too
    out.set(id, { id, name: r.body?.name ?? id, ...(r.body?.data?.['sandbox'] ? { kind: 'sandbox' as const, ...(at > 0 && { of: String(r.id).slice(0, at) }) } : {}) });
  }
  return out;
}

/** And every other computer this client reaches, by its name (R3-10: the phone's All computers showed a Mac's rows with
 *  nothing saying they were the Mac's): a row from a wisp that isn't the open one says where it runs. Pure. */
export function withPeers(ms: ReadonlyMap<string, MachineRef>, peers: readonly string[], home: string, name: (peer: string) => string): Map<string, MachineRef> {
  const out = new Map(ms);
  for (const p of peers) if (p !== home && !out.has(p)) out.set(p, { id: p, name: name(p) || p });
  return out;
}

const onMachines = new WeakMap<SessionRow, { m: MachineRef | undefined; out: SessionRow }>();
/** The row with the machine it runs on (rows from this wisp: none), the same object while that doesn't change. */
export function onMachine(s: SessionRow, m: MachineRef | undefined): SessionRow {
  const had = onMachines.get(s);
  if (had && had.m?.id === m?.id && had.m?.kind === m?.kind && had.m?.name === m?.name) return had.out;
  const out = m ? ({ ...s, machine: m } as SessionRow) : s;
  onMachines.set(s, { m, out });
  return out;
}

/** The row with the project its folder is in (`projectId`), the same object while that doesn't change. */
const placed = new WeakMap<SessionRow, { ps: readonly ProjectView[]; out: SessionRow }>();
export function inProjectOf(s: SessionRow, ps: readonly ProjectView[]): SessionRow {
  const had = placed.get(s);
  if (had?.ps === ps) return had.out;
  // a worktree run belongs to the repo its worktree came from, not the folder it runs in (QA round 1 #9); the flat row
  // carries both its summary's fields and its body's `ext`
  const p = projectOfRow({ summary: s, body: s }, ps);
  const id = p?.id;
  // its marks show the project's two letters in its colour (owner 2026-12-11): the server's row has neither, so they
  // come from the project; a folder in no project is coloured by its name
  const color = (p?.color ?? (s.project ? projectColor(s.project, s.color) : undefined)) as SessionRow['color'];
  const name = p?.name ?? s.project;
  // a task in several projects (runtime.create's `dirs`, ship's `also`): found under each in the list's filter, its
  // badge stacked with theirs; one project, no `places`
  const all = s.dirs?.length || s.also?.length ? taskProjects({ summary: s, body: s }, ps) : [];
  const places = all.length > 1 ? (all as SessionRow['places']) : undefined;
  const sig = (x: SessionRow['places']): string => (x ?? []).map((a) => `${a.id ?? ''}:${a.name}:${a.color}`).join(',');
  const same = (r: SessionRow): boolean => r.projectId === id && r.color === color && r.projectName === name && sig(r.places) === sig(places);
  const out = had && same(had.out) ? had.out : same(s) ? s : ({ ...s, projectId: id, color, projectName: name, places } as SessionRow);
  placed.set(s, { ps, out });
  return out;
}

/**
 * The list's rows from the server's, each made once per server row: the entity list keeps an unchanged row as the same
 * object, so a patch to one task (a stream's token, every 20th) makes that one row again, not all 5,000 (perf r1 #15:
 * 190 ms of a phone's stream at 4×). A new projects or machines list makes them all again.
 */
export function rowMaker(): ((raw: readonly SessionRow[], keys: readonly unknown[], ps: readonly ProjectView[], ms: ReadonlyMap<string, MachineRef>) => SessionRow[]) & {
  readonly one: (raw: SessionRow | undefined, key: string, ps: readonly ProjectView[], ms: ReadonlyMap<string, MachineRef>) => SessionRow | undefined;
} {
  let made = new WeakMap<object, { key: string; row: SessionRow }>();
  let at: [unknown, unknown] = [undefined, undefined];
  const sync = (ps: readonly ProjectView[], ms: ReadonlyMap<string, MachineRef>): void => {
    if (at[0] !== ps || at[1] !== ms) {
      at = [ps, ms];
      made = new WeakMap();
    }
  };
  const one = (r: SessionRow | undefined, key: string, ps: readonly ProjectView[], ms: ReadonlyMap<string, MachineRef>): SessionRow | undefined => {
    if (!r) return r;
    sync(ps, ms);
    const hit = made.get(r as object);
    if (hit?.key === key) return hit.row;
    const sep = key.indexOf(':');
    const peer = sep >= 0 ? key.slice(0, sep) : key;
    const row = onMachine(inProjectOf(flatSession(r), ps), ms.get(peer));
    made.set(r as object, { key, row });
    return row;
  };
  const all = (raw: readonly SessionRow[], keys: readonly unknown[], ps: readonly ProjectView[], ms: ReadonlyMap<string, MachineRef>): SessionRow[] => {
    sync(ps, ms);
    return raw.map((r, i) => one(r, String(keys[i] ?? ''), ps, ms) as SessionRow);
  };
  all.one = one;
  return all;
}

function createModel(client: PluginClient): ListModel {
  const view = client.defineStore<ViewState>({ id: `${client.id}.view`, version: 1, defaults: { filter: 'all', toggled: [] }, check: checkView, persist: true });
  const keys = client.entities.keys(KIND.session);
  // the server's rows, flat (body, columns, summary: model/wire.ts)
  const raw = client.entities.list<Session>(KIND.session);
  // the projects in your order; a task is in the one that holds its folder (v1 projectFor)
  const projectRows = client.entities.list<unknown>(KIND.project);
  // this wisp's order, never another computer's, and the next one's once the phone launches it (setHome without a
  // reload: the model is made once per client, so a home read here once kept the first computer's order)
  const homeOrder = homeSetting(client, PROJECT_ORDER);
  const projects = computed(() => projectList(projectRows(), homeOrder()));
  const homeTaskOrder = homeSetting(client, TASK_ORDER);
  const taskOrder = computed(() => normalizeTaskOrder(homeTaskOrder()));
  // a row from another wisp: which machine it is (a sandbox shows as Sandbox), from wisp.machines' rows
  // by key: a synced row's own id is the bare machine id; the key (`<computer>:<id>`) says which computer keeps it
  type MachineRow = { id: string; body?: { peer?: string | null; name?: string; data?: Record<string, unknown> } };
  const machineKeys = client.entities.keys('machines_peer');
  const machineRows = computed(() => machineKeys().map((k) => ({ ...(client.entities.row<MachineRow>('machines_peer', k)() as MachineRow | undefined), id: String(k) })));
  const peerList = client.peers.list();
  const machines = computed(() => withPeers(machinesByPeer(machineRows()), peerList(), (client.homeNow ?? ((): PeerId => client.home))(), (p) => client.peers.name(p as PeerId)));
  const make = rowMaker();
  const rows = computed(() => make(raw(), keys(), projects(), machines()));
  // Scheduled and Drafts: wisp.later's plans, on its own topic, from this wisp: watched under a scope per home, so a
  // new home takes the watch and the last one's ends
  let later: Scope | undefined;
  const homeNow = client.homeNow ?? ((): PeerId => client.home); // a hand-made client (a test's) may lack it
  client.scope.add(
    effect(() => {
      const home = homeNow();
      untracked(() => {
        later?.dispose();
        later = client.scope.child('later');
        client.watch(home, LATER_TOPIC as never, later);
      });
    }),
  );
  const planRows = client.entities.list<unknown>(KIND.plan);
  const plans = computed(() =>
    planRows()
      .map(listPlan)
      .filter((p): p is Plan => p !== undefined),
  );
  const filtered = createPlacement();
  const unfiltered = createPlacement();
  const crew = signal<string | undefined>(undefined);
  const computer = signal<string | undefined>(undefined);
  // the Crew section's members, when it nests their jobs (the stacked list)
  const nest = signal(false);
  const expanded = signal<ReadonlySet<string>>(new Set());
  const memberRows = client.entities.list<{ id: string }>('crew_member');
  const nested = computed(() => (nest() ? [...new Set(memberRows().map((m) => m.id))].sort() : undefined));
  // the pick without projects removed since it was saved (once the projects are known): a pick of only those is All
  const picked = computed(() => {
    const ps = projects();
    const f = view.value().filter;
    return ps.length > 0 ? pickValue(parsePick(f, ps.map((p) => p.id))) : f;
  });
  const filterOf = (_v: DeepReadonly<ViewState>, who: string | undefined, under: readonly string[] | undefined): Filter => ({
    project: picked(),
    ...(who !== undefined && { crew: who }),
    ...(under && { underMember: underMemberOf(new Set(under)) }),
    ...(computer() !== undefined && { computer: computer() as string }),
  });
  const sections = computed(() => {
    const under = nested();
    return filtered({ keys: keys(), rows: rows(), plans: plans(), filter: filterOf(view.value(), crew(), under), filterKey: `${picked()}|${crew() ?? ''}|${under?.join(',') ?? '-'}|${computer() ?? '*'}`, order: taskOrder() });
  });
  // when unfiltered (the common case), reuse `sections()` directly instead of running a second 5k-row placement scan
  const everything = computed(() =>
    picked() === 'all' && crew() === undefined && nested() === undefined && computer() === undefined
      ? sections()
      : unfiltered({ keys: keys(), rows: rows(), plans: plans(), filter: ALL, filterKey: 'all', order: taskOrder() }),
  );
  const needsCount = computed(() => everything().needs.filter((e) => (e.kind === 'task' ? needsYou(e.s) : e.kind === 'group' && e.runs.some((r) => needsYou(r.s)))).length);
  const agentList = client.entities.list<Agent>(KIND.agent);
  const agents = computed(() => new Map(agentList().map((a) => [a.id, a])));
  return {
    view,
    keys,
    rows,
    sections,
    everything,
    needsCount,
    projects,
    reorderProjects: (id, before) => {
      const value = reordered(
        projects().map((p) => p.id),
        id,
        before,
      );
      void client.run(setOrder, { peer: client.home, value }).catch(() => undefined);
    },
    taskOrder,
    agents,
    row: (key) => {
      const r = client.entities.row<Session>(KIND.session, key);
      const ks = String(key);
      // shares rowMaker's WeakMap cache so scrolling rows hit in O(1) without recomputing flatSession/inProjectOf/onMachine
      return computed(() => make.one(r() as SessionRow | undefined, ks, projects(), machines()));
    },
    crew,
    setCrew: (id) => crew(id),
    setComputer: (peer) => computer(peer),
    setNest: (on) => nest(on),
    setFilter: (project) => view.set((v) => ({ filter: project, toggled: [...v.toggled] })),
    toggleSection: (id) => view.set((v) => ({ filter: v.filter, toggled: v.toggled.includes(id) ? v.toggled.filter((x) => x !== id) : [...v.toggled, id] })),
    expanded,
    toggleSubs: (key) => {
      const next = new Set(untracked(expanded));
      if (!next.delete(key)) next.add(key);
      expanded(next);
    },
  };
}
