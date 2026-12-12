// Which section every task sits in, and in what order: v1's groups() (web/js/features/feed.js:85),
// pure. Needs you, Working, Waiting, For later, Done and Archived; Drafts and Waiting's plans
// are rows of their own (plans.ts). Compare runs (one launch on several harnesses, one groupId) are
// one task while two or more sit on the same side of archived.

import { awaitsRun, parsePick, reportNeedsYou, shipNeedsYou } from '@wisp/shell/pure';
import type { EntityKey, Plan, Row, Session, SessionRow } from '../types.ts';
import { orderIdOf, rankMap } from './order-read.ts';

/** `scheduled` is the section titled Waiting: what waits on something other than you (the owner, 2026-12-12: Shipping
 *  and Scheduled are one section): a follow-up or check-in its agent scheduled, a CI run or PR checks it waits on, a
 *  shipped PR on its way to land, a scheduled task or reminder that hasn't started. Its id stays `scheduled`, so the
 *  `section.scheduled` part, the collapsed sections and your manual order carry over. */
export type SectionId = 'pinned' | 'needs' | 'working' | 'scheduled' | 'drafts' | 'forLater' | 'done' | 'archived';
/** Pinned leads (the owner's delegate, 2026-11-18, QA round 3 #11: v2's own section; v1 had no pin), then v1's. */
export const SECTION_IDS: readonly SectionId[] = ['pinned', 'needs', 'working', 'scheduled', 'drafts', 'forLater', 'done', 'archived'];

export interface Keyed {
  readonly key: EntityKey;
  readonly s: SessionRow;
}

/** One entry of a section: a task, or a compare task with a row per run. */
export type Entry =
  /** `subs`: the subagents it delegated (their `parentId` is this task), oldest first; they fold under its row */
  | { readonly kind: 'task'; readonly key: EntityKey; readonly s: SessionRow; readonly subs?: readonly Keyed[] }
  | { readonly kind: 'group'; readonly key: string; readonly runs: readonly Keyed[]; readonly state: Session['state']; readonly updatedAt: number }
  | { readonly kind: 'plan'; readonly key: string; readonly plan: Row<Plan> };

export type Sections = Readonly<Record<SectionId, readonly Entry[]>>;

export interface Filter {
  /** a project id, or 'all' */
  readonly project: string;
  /** a crew member: only its jobs; undefined: everything */
  readonly crew?: string;
  /** a crew member's job that lives under that member, not in the list (crew rail) */
  readonly underMember?: (s: SessionRow) => boolean;
  /** the phone apps' computer filter (ADR-0065 step 13): only the rows of this peer (keys `<peer>:…`) and of the
   *  sandboxes it keeps (`machine.of`); undefined: all */
  readonly computer?: string;
}

export const ALL: Filter = { project: 'all' };

/** The projects a filter names: [] for 'all'; several picked are their ids joined by commas (shell's project-pick.ts). */
export const pickOf = (project: string): readonly string[] => parsePick(project);

/** The projects a task (or a plan) is in: its own, then each other folder it also works in. */
type InProjects = { readonly projectId?: string | null | undefined; readonly also?: SessionRow['also']; readonly places?: SessionRow['places'] };
export const projectsOf = (s: InProjects): readonly string[] =>
  [s.projectId, ...(s.also ?? []).map((a) => a.projectId), ...(s.places ?? []).map((a) => a.id)].filter((x): x is string => typeof x === 'string' && x !== '');

export const inProject = (s: InProjects, project: string): boolean => {
  const pick = pickOf(project);
  return pick.length === 0 || projectsOf(s).some((id) => pick.includes(id));
};

/** The projects an entry is in (a compare task: its first run's). */
export const entryProjects = (e: Entry): readonly string[] => {
  const s = e.kind === 'plan' ? e.plan : lead(e);
  return s ? projectsOf(s) : [];
};

/** Can it be saved for later: finished, and not archived (actions.js canSaveForLater). */
export const canSaveForLater = (s: SessionRow): boolean => !s.pending && !s.archived && (s.state === 'review' || s.state === 'done');

/** Saved for later: out of Needs you, Scheduled and Done meanwhile (core/state.js isForLater). */
export const isForLater = (s: SessionRow): boolean => !!s.forLater && !s.archived && !s.reminder && !s.pending && (s.state === 'review' || s.state === 'done');

/** Waiting on follow-ups (design/later.md): in Scheduled, out of Needs you. A finished one whose report still wants you
 *  (it asks, is blocked or stopped short: `reportNeedsYou`) stays in Needs you though its agent scheduled a check-in.
 *  One whose agent waits on a CI run or a PR's checks (`awaitsRun`) is scheduled too: nothing for you until it ends. */
export function isScheduled(s: SessionRow): boolean {
  if (s.archived || s.forLater) return false;
  if (s.state === 'done') return !!s.later?.length || !!s.held?.waiting;
  return s.state === 'review' && !s.reminder && !s.held && !s.pending && !(s.tui && s.term) && (!!s.later?.some((l) => !l.remind) || awaitsRun(s)) && !reportNeedsYou(s);
}

/** Shipped: wisp.ship is committing, pushing or opening its PR, or the PR it opened is still open (on its way to land).
 *  A task that runs, asks or failed sits where that says; one marked done is done. */
const shipped = (s: SessionRow): boolean => s.state === 'review' && (!!s.shipping || s.pr?.state === 'OPEN');

/** Shipped, and its PR wants you (a failing check, a conflict, changes requested) or its report is unread: back in
 *  Needs you. The shell's rule (`shipNeedsYou`, rows-view.ts), so Home and the chips agree. */
const shipAttention = (s: SessionRow): boolean => shipped(s) && shipNeedsYou(s.pr, !!s.unread);

/** Asking you, failed, a report you haven't read, or a shipped PR that wants you: the tab title, the dots, the
 *  project counts. */
export const needsYou = (s: SessionRow): boolean =>
  !isForLater(s) && !s.archived && !isScheduled(s) && (s.state === 'waiting' || s.state === 'error' || (s.state === 'review' && (!!s.unread || shipAttention(s))));

/** In Shipping: shipped and quiet, until its PR lands. One that needs you (shipAttention) sits in Needs you. */
export const isShipping = (s: SessionRow): boolean => shipped(s) && !shipAttention(s);

/** When a scheduled task's next thing happens: its follow-up, or its held run's reset. */
export const nextAt = (s: SessionRow): number => Math.min(s.later?.[0]?.at ?? Infinity, s.held?.waiting ? (s.held.until ?? Infinity) : Infinity);

/** Soonest first; two with no time ahead (Infinity) tie, for the next key. */
const timeOrder = (a: number, b: number): number => (a === b ? 0 : a - b);

/** A terminal task with its terminal open is being worked on, by you and its agent. */
const inTerm = (s: SessionRow): boolean => !!s.tui && !!s.term && s.state === 'review';

const groupState = (runs: readonly Keyed[]): Session['state'] =>
  runs.some((r) => r.s.state === 'waiting') ? 'waiting'
  : runs.some((r) => r.s.state === 'running') ? 'running'
  : runs.every((r) => r.s.state === 'done') ? 'done'
  : 'review';

/** Rows of one compare launch on the same side of archived, oldest first. */
function runsByGroup(all: readonly Keyed[]): Map<string, Keyed[]> {
  const out = new Map<string, Keyed[]>();
  for (const k of all) {
    if (!k.s.groupId) continue;
    const id = `${k.s.groupId}${k.s.archived ? ':a' : ''}`;
    const list = out.get(id);
    if (list) list.push(k);
    else out.set(id, [k]);
  }
  for (const list of out.values()) list.sort((a, b) => a.s.createdAt - b.s.createdAt);
  return out;
}

/** The task as a whole: asking if any run asks, working while any works, done once all are. */
function entryOf(k: Keyed, groups: Map<string, Keyed[]>): Entry {
  const runs = k.s.groupId ? groups.get(`${k.s.groupId}${k.s.archived ? ':a' : ''}`) : undefined;
  if (!runs || runs.length < 2) return { kind: 'task', key: k.key, s: k.s };
  return { kind: 'group', key: `g:${k.s.groupId}${k.s.archived ? ':a' : ''}`, runs, state: groupState(runs), updatedAt: Math.max(...runs.map((r) => r.s.updatedAt)) };
}

/** What the sort keys read off an entry: a group reads as its first run, with its own state. */
const lead = (e: Entry): SessionRow | undefined => (e.kind === 'task' ? e.s : e.kind === 'group' ? e.runs[0]?.s : undefined);
const stateOf = (e: Entry): Session['state'] | undefined => (e.kind === 'group' ? e.state : lead(e)?.state);
const updatedOf = (e: Entry): number => (e.kind === 'group' ? e.updatedAt : (lead(e)?.updatedAt ?? 0));
const createdOf = (e: Entry): number => (e.kind === 'group' ? Math.min(...e.runs.map((r) => r.s.createdAt)) : (lead(e)?.createdAt ?? 0));

/** A subagent's lead's key: the same peer's `<peer>:<parentId>`. */
const leadKeyOf = (k: Keyed): string | undefined =>
  k.s.parentId ? `${k.key.slice(0, k.key.length - String(k.s.id).length)}${k.s.parentId}` : undefined;

/** A subagent's place under its lead: asking you first, then working, then the rest (the mock the owner picked,
 *  2026-12-11); oldest first within each. */
const subRank = (s: SessionRow): number => (s.state === 'waiting' || s.state === 'error' ? 0 : s.state === 'running' ? 1 : 2);

/** Every lead's subagents, by the lead's key (archived ones left out: they're gone from the lead too). */
function subsByLead(all: readonly Keyed[]): Map<string, Keyed[]> {
  const out = new Map<string, Keyed[]>();
  for (const k of all) {
    const lead = leadKeyOf(k);
    if (lead === undefined || k.s.archived) continue;
    const list = out.get(lead);
    if (list) list.push(k);
    else out.set(lead, [k]);
  }
  for (const list of out.values()) list.sort((a, b) => subRank(a.s) - subRank(b.s) || a.s.createdAt - b.s.createdAt);
  return out;
}

function visibleEntries(all: readonly Keyed[], f: Filter): Entry[] {
  const groups = runsByGroup(all);
  const subs = subsByLead(all);
  const seen = new Set<string>();
  const out: Entry[] = [];
  for (const k of all) {
    const s = k.s;
    if (!inProject(s, f.project)) continue;
    // one computer: its rows, and those of the sandboxes it keeps (their own peers', ADR-0192: started from a phone)
    if (f.computer !== undefined && !k.key.startsWith(`${f.computer}:`) && s.machine?.of !== f.computer) continue;
    const mine = f.crew !== undefined && s.crew?.id === f.crew;
    if (f.crew !== undefined && !mine) continue;
    // a crew job for another task lives under its member, unless it needs you
    if (f.underMember?.(s) && !needsYou(s) && !mine) continue;
    if (s.parentId) continue; // a subagent: under its lead (rows.ts nests the open one)
    const found = entryOf(k, groups);
    const its = found.kind === 'task' ? subs.get(found.key) : undefined;
    const e: Entry = its && found.kind === 'task' ? { ...found, subs: its } : found;
    if (e.kind === 'group') {
      if (seen.has(e.key)) continue;
      seen.add(e.key);
    }
    out.push(e);
  }
  return out;
}

const forLaterAt = (e: Entry): number => lead(e)?.forLater?.at ?? 0;
const everyRun = (e: Entry, p: (s: SessionRow) => boolean): boolean => (e.kind === 'group' ? e.runs.every((r) => p(r.s)) : !!lead(e) && p(lead(e) as SessionRow));
const anyRun = (e: Entry, p: (s: SessionRow) => boolean): boolean => (e.kind === 'group' ? e.runs.some((r) => p(r.s)) : !!lead(e) && p(lead(e) as SessionRow));

/** Every task by section, each in v1's order (with `order` leading Needs you, Working, Scheduled and For later;
 *  Done and Archived ignore it). Plans and drafts come from `plans`. */
export function sections(all: readonly Keyed[], f: Filter = ALL, plans: readonly Row<Plan>[] = [], order: readonly string[] = []): Sections {
  const every = visibleEntries(all, f);
  const rank = rankMap(order);
  const byRank = (a: Entry, b: Entry): number => (rank.get(orderIdOf(a)) ?? Number.MAX_SAFE_INTEGER) - (rank.get(orderIdOf(b)) ?? Number.MAX_SAFE_INTEGER);
  const archived = (e: Entry): boolean => !!lead(e)?.archived;
  // pinned: at the top, latest first, out of the other sections meanwhile (an archived one stays in Archived)
  const isPinned = (e: Entry): boolean => e.kind !== 'plan' && !archived(e) && anyRun(e, (s) => s.pinned === true);
  const pinned = every.filter(isPinned).sort((a, b) => updatedOf(b) - updatedOf(a));
  const forLater = every.filter((e) => !isPinned(e) && everyRun(e, isForLater)).sort((a, b) => byRank(a, b) || forLaterAt(b) - forLaterAt(a));
  const live = every.filter((e) => !archived(e) && !isPinned(e) && !everyRun(e, isForLater));
  const scheduled = (e: Entry): boolean => e.kind === 'task' && isScheduled(e.s);
  const term = (e: Entry): boolean => e.kind === 'task' && inTerm(e.s);
  // Needs you: manually ordered first, then asking, then the latest (including error tasks so they never vanish)
  // a compare task is shipped once a run ships and no run works or needs you (the same rule as one task's)
  const shipped = (e: Entry): boolean =>
    e.kind === 'task' ? isShipping(e.s) : e.kind === 'group' && e.state === 'review' && anyRun(e, isShipping) && !anyRun(e, needsYou);
  const needs = live
    .filter((e) => (stateOf(e) === 'review' || stateOf(e) === 'waiting' || stateOf(e) === 'error') && !term(e) && !scheduled(e) && !shipped(e))
    .sort((a, b) => byRank(a, b) || Number(stateOf(b) === 'waiting') - Number(stateOf(a) === 'waiting') || updatedOf(b) - updatedOf(a));
  // shipped and quiet: Waiting, with what's scheduled
  const shipping = live.filter((e) => shipped(e) && !term(e) && !scheduled(e));
  // Working keeps manual order first, then launch order so the list doesn't reshuffle on every tool call
  const working = live.filter((e) => stateOf(e) === 'running' || term(e)).sort((a, b) => byRank(a, b) || createdOf(b) - createdOf(a));
  const plansIn = (kind: 'drafts' | 'scheduled'): Entry[] =>
    f.crew !== undefined ? [] : plans.filter((p) => (kind === 'drafts') === (p.kind === 'draft') && inProject(p, f.project)).map((plan) => ({ kind: 'plan', key: `p:${plan.id}`, plan }));
  const atOf = (e: Entry): number => (e.kind === 'plan' ? e.plan.at : e.kind === 'task' ? nextAt(e.s) : Infinity);
  // Waiting: your order first, then what comes soonest, then what has no time ahead (a shipped PR, an awaited run), latest first
  const sched = [...live.filter(scheduled), ...shipping, ...plansIn('scheduled')].sort((a, b) => byRank(a, b) || timeOrder(atOf(a), atOf(b)) || updatedOf(b) - updatedOf(a));
  const drafts = plansIn('drafts').sort((a, b) => (b.kind === 'plan' ? b.plan.at : 0) - (a.kind === 'plan' ? a.plan.at : 0));
  const done = live.filter((e) => stateOf(e) === 'done' && !scheduled(e)).sort((a, b) => updatedOf(b) - updatedOf(a));
  const arch = every.filter(archived).sort((a, b) => updatedOf(b) - updatedOf(a));
  return { pinned, needs, working, scheduled: sched, drafts, forLater, done, archived: arch };
}

/** For later's heading says what a crew member filed there unread: nothing pings for it. */
export const freshForLater = (list: readonly Entry[]): number => list.filter((e) => anyRun(e, (s) => !!s.unread && s.forLater?.by === 'crew')).length;

/** Every key the sections show, for pruning what's gone. */
export function keysShown(sec: Sections): Set<string> {
  const out = new Set<string>();
  for (const id of SECTION_IDS) for (const e of sec[id]) out.add(e.key);
  return out;
}
