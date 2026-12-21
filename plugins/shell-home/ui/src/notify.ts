// Notifications when a task finishes or asks (v1 web/js/features/notify.js): a toast in the app,
// and a system notification through the platform module when wisp isn't in front. The decider is
// pure (`noticeFor`): a row's previous and next value in, the words out. The wiring follows each
// row with its own effect, so a change to one task costs one comparison, never a pass over the list.

import { createScope, effect, entityKey, untracked, type EntityKey, type Nav, type PluginClient, type SessionId, type SettingRow, type Target } from '@wisp/client';
import type { Platform } from '@wisp/shell/platform';
import { projectList, projectOfRow, reportNeedsYou } from '@wisp/shell/pure';
import type { Toaster } from '@wisp/ui';
import { asking } from './needs.ts';
import { SESSION, type TaskRow } from './types.ts';
import './i18n/lazy.ts';

export type T = (key: string, vars?: Readonly<Record<string, string | number>>) => string;

export interface Notice {
  readonly tag: string;
  /** the toast's line and the notification's title */
  readonly head: string;
  readonly title: string;
  readonly body: string;
  readonly asks: boolean;
}


const GOAL_END = new Set(['met', 'impossible', 'out', 'paused']);

/** What a goal's end says, or undefined when the goal hasn't ended. */
function goalVerb(r: TaskRow, t: T): string | undefined {
  const g = r.goal;
  if (!g || !GOAL_END.has(g.status)) return undefined;
  if (g.status === 'met') return (g.round ?? 1) > 1 ? t('shell-home.notify.metRounds', { title: r.title, n: g.round ?? 1 }) : t('shell-home.notify.met', { title: r.title });
  return t(`shell-home.notify.${g.status}`, { title: r.title });
}

/** When a finished task's agent checks back (a follow-up it scheduled, `resume_later`; not a reminder), by the list's
 *  rule for Scheduled (shell-list isScheduled): undefined when its report still wants you or nothing is scheduled. */
export function followUpAt(r: TaskRow): number | undefined {
  if (r.state !== 'review' || r.reminder || reportNeedsYou(r)) return undefined;
  const items = (r.ext?.['wisp.later'] as { readonly later?: unknown } | undefined)?.later;
  if (!Array.isArray(items)) return undefined;
  const at = (items as readonly { readonly at?: unknown; readonly remind?: unknown }[])
    .filter((l) => !l.remind && typeof l.at === 'number')
    .map((l) => l.at as number);
  return at.length ? Math.min(...at) : undefined;
}

/** 20:00 today, Tue 8:00 another day (the machine plugin's clock) */
function clockAt(at: number, now: number): string {
  const d = new Date(at);
  const hm = `${d.getHours()}:${String(d.getMinutes()).padStart(2, '0')}`;
  return new Date(now).toDateString() === d.toDateString() ? hm : `${d.toLocaleDateString(undefined, { weekday: 'short' })} ${hm}`;
}

/**
 * The notice a change deserves, or null. It fires on the edge: a run that ended (running → not)
 * or a question that appeared. A task run in several places says so once, when its last run ends.
 */
export function noticeFor(
  prev: TaskRow | undefined,
  next: TaskRow,
  o: { siblings: readonly TaskRow[]; t: T; member?: (id: string) => string | undefined; project?: (r: TaskRow) => string | undefined; now?: number },
): Notice | null {
  const titleOf = (r: TaskRow): string => titled(r, o.project?.(r));
  const { t } = o;
  if (next.archived) return null;
  const asks = asking(next) && !(prev && asking(prev));
  const finished = prev?.state === 'running' && next.state !== 'running' && !asking(next);
  if (!asks && !finished) return null;
  // a factory's station says nothing when it ends: its run tells you when it waits on you, ends or fails (ADR-0114)
  if (finished && next.factoryStation) return null;
  // a member's job: their name says who's reporting (v1 notify.js); one that left reads as any task
  const name = next.crew ? (next.crew.name ?? (next.crew.id ? o.member?.(next.crew.id) : undefined)) : undefined;
  // a stopped run says so: "… is ready" read as if the job was done (R5-04)
  const stopped = finished && next.stopped === true;
  if (next.crew && name) {
    const head = asks
      ? t('shell-home.notify.memberAsks', { name, title: next.title })
      : t(stopped ? 'shell-home.notify.memberStopped' : 'shell-home.notify.member', { name, title: next.title });
    return { tag: next.id, head, title: `${name}: ${next.title}`, body: (asks ? next.question : next.preview) ?? '', asks };
  }
  if (asks) {
    const head = next.approval ? t('shell-home.notify.approval', { title: next.title }) : t('shell-home.notify.question', { title: next.title });
    return { tag: next.id, head, title: titleOf(next), body: next.question ?? '', asks };
  }
  const runs = next.groupId ? o.siblings.filter((x) => x.groupId === next.groupId && !x.archived) : [];
  if (runs.length > 1 && runs.some((x) => x.id !== next.id && x.state === 'running')) return null; // the last run says it
  if (stopped) return { tag: next.id, head: t('shell-home.notify.stopped', { title: next.title }), title: titleOf(next), body: next.preview ?? '', asks };
  const goal = goalVerb(next, t);
  // its agent scheduled a check-in and the list shows it in Scheduled: "… is ready" read as if the job was done
  const back = goal ? undefined : followUpAt(next);
  if (back !== undefined)
    return { tag: next.id, head: t('shell-home.notify.scheduled', { title: next.title, at: clockAt(back, o.now ?? Date.now()) }), title: titleOf(next), body: next.preview || t('shell-home.notify.bodyScheduled'), asks };
  const head = goal ?? (runs.length > 1 ? t('shell-home.notify.runs', { title: next.title, n: runs.length }) : t('shell-home.notify.ready', { title: next.title }));
  const body = goal ? (next.goal?.last?.why ?? '') : next.preview || t('shell-home.notify.bodyReady');
  return { tag: next.id, head, title: titleOf(next), body, asks };
}

/** Settings → Notifications' switch (`settings.notify`: 'on' | 'off', or a boolean). v1 notify.js: off until you
 * turn it on there; the browser allowing notifications isn't the same as wanting them. */
export const NOTIFY_KEY = 'settings.notify';
export function notifyOn(v: unknown): boolean {
  return v === true || v === 'on';
}

/** A key's id: `<peer>:<id>` → `<id>` (an id alone stays). */
const bareId = (k: string): string => k.slice(k.indexOf(':') + 1);

/** A notice's title: the project's name (as New task and the list say it, R3-10: not its folder, "wisp-2"), else the
 *  folder the summary names, then the task's. */
const titled = (r: TaskRow, project: string | undefined): string => {
  const p = project ?? r.project;
  return p ? `${p}: ${r.title}` : r.title;
};

/** A session row as the store keeps it (`body` and `summary` json columns) read flat, as the list reads it:
 * the summary's `question`, `approval`, `preview`, `goal` at the top. A flat row is its own. */
export function flatRow(raw: unknown): TaskRow | undefined {
  if (!raw || typeof raw !== 'object') return undefined;
  const top = raw as Record<string, unknown>;
  const part = (k: string): Record<string, unknown> => (top[k] && typeof top[k] === 'object' ? (top[k] as Record<string, unknown>) : {});
  if (!('body' in top) && !('summary' in top)) return raw as TaskRow;
  const out: Record<string, unknown> = { ...part('body'), ...part('summary') };
  for (const [k, v] of Object.entries(top)) if (k !== 'body' && k !== 'summary' && v !== undefined) out[k.replace(/_([a-z])/g, (_m, c: string) => c.toUpperCase())] = v;
  // a crew member's job: the crew's note in `ext` (CrewExt), read as `crew` (the list reads it the same way)
  const job = (out['ext'] as Record<string, unknown> | undefined)?.['wisp.crew'] as { id?: unknown } | undefined;
  if (job && typeof job.id === 'string' && out['crew'] === undefined) out['crew'] = { id: job.id };
  if (out['question'] === '') delete out['question'];
  if (out['approval'] === false) delete out['approval'];
  return out as unknown as TaskRow;
}

/** A turn row as the store keeps it, what a notice reads of it. */
interface TurnSaid {
  readonly session_id?: string;
  readonly idx?: number;
  readonly body?: { readonly text?: string; readonly presentation?: { readonly blocks?: readonly { readonly type?: string; readonly text?: string; readonly summary?: string }[] } };
}

/** The answer a finished task's notice says when its row has no preview (R4-05: the server sent `preview: ""` for an
 *  answer that was markdown only, and the notice said "Ready for review"): the first line of its latest turn's words
 *  (the hero's summary, its markdown, or its text), from the turns the phone holds (the task open, or opened before). */
export function answerOf(turns: readonly unknown[], id: string): string | undefined {
  let last: TurnSaid | undefined;
  for (const x of turns as readonly TurnSaid[]) if (x?.session_id === id && (last === undefined || (x.idx ?? 0) >= (last.idx ?? 0))) last = x;
  const blocks = last?.body?.presentation?.blocks ?? [];
  const words = blocks.find((b) => b.type === 'hero')?.summary ?? blocks.find((b) => b.type === 'markdown')?.text ?? last?.body?.text ?? '';
  const line = words
    .split('\n')
    .map((l) => l.replace(/^[#>*\-\s]+/, '').trim())
    .find((l) => l.length > 0);
  if (!line) return undefined;
  return line.length > 140 ? `${line.slice(0, 139)}…` : line;
}

/** How long a run's end waits for its answer's preview before it is said without (ms). */
export const PREVIEW_WAIT_MS = 3_000;

export interface NotifierDeps {
  readonly client: PluginClient;
  readonly platform: Platform;
  readonly toast?: Toaster;
  readonly nav?: () => Nav;
  /** wisp is in front (the window has focus, the app is in the foreground) */
  readonly focused: () => boolean;
  /** added 2026-12-06 (IOS-15): wisp is on screen, focused or not. The phone app passes it: the iPhone's web view says
   *  it has no focus for a while after it comes back, and a task that finished behind it, heard then, got a note posted
   *  over that very task. The task you're looking at is judged by this when given, else by `focused`. */
  readonly onScreen?: () => boolean;
  /** how many of the open computer's tasks are still to be heard from (`watched`), each time that changes: the phone app keeps itself alive in
   *  the background while there are any, so this notifier is still here when they end or ask (ADR-0178) */
  readonly onWatching?: (n: number) => void;
  /** whether to post system notifications, when this device decides it (the phone apps: their own switch); without
   *  it, the computer's `settings.notify` (the desktop's switch) */
  readonly enabled?: () => boolean;
}

/** A task wisp should still tell you about: running, or asking or waiting on an approval (an answer sends it on). Not
 *  a subagent: its lead is the task the list shows, and it runs while they do (the phone said 3 for 1 working). */
export function watched(r: TaskRow | undefined): boolean {
  return !!r && !r.archived && !r.parentId && (r.state === 'running' || asking(r));
}

/** Follows every task row; tells you when one finishes or asks, unless you're looking at it. */
export function startNotifier(d: NotifierDeps): () => void {
  const { client } = d;
  const t: T = (k, v) => client.t(k, v);
  const rows = new Map<EntityKey, { prev: TaskRow | undefined; stop: () => void }>();
  const live = new Set<EntityKey>(); // the rows `watched` says are still to be heard from
  let told = -1;
  // only the computer this shell has open: the store keeps other computers' rows too (All computers, the last one open),
  // and the phone's words say "on <this computer>" (a Mac's running task held the app on the cloud computer)
  const mine = `${String(client.home)}:`;
  const count = (key: EntityKey, row: TaskRow | undefined): void => {
    if (watched(row) && String(key).startsWith(mine)) live.add(key);
    else live.delete(key);
    if (live.size !== told && d.onWatching) untracked(() => d.onWatching?.((told = live.size)));
  };
  // a run's end waiting for its answer's preview (PREVIEW_WAIT_MS at most)
  const waits = createScope('notify-waits');
  const waiting = new Map<EntityKey, { n: Notice; cancel: () => void }>();
  const unhold = (key: EntityKey): void => {
    waiting.get(key)?.cancel();
    waiting.delete(key);
  };
  const hold = (key: EntityKey, n: Notice, row: TaskRow): void => {
    unhold(key);
    waiting.set(key, {
      n,
      cancel: waits.timeout(PREVIEW_WAIT_MS, () => {
        waiting.delete(key);
        untracked(() => {
          // the row as it stands now: a follow-up its agent set as the run ended changes the words
          const now = flatRow(client.entities.peek<unknown>(SESSION, key)) ?? row;
          tell(key, withAnswer(key, again(now) ?? n), now);
        });
      }),
    });
  };
  // no preview on the row: its latest turn's words, when the phone holds them (R4-05)
  const turnRows = client.entities.list<unknown>('turn');
  const withAnswer = (key: EntityKey, n: Notice): Notice => {
    const said = untracked(() => answerOf(turnRows() as readonly unknown[], bareId(String(key))));
    return said ? { ...n, body: said } : n;
  };
  // the project a task is in, by name (as New task and the list say it), from the open computer's projects
  const projectRows = client.entities.list<unknown>('project');
  const project = (r: TaskRow): string | undefined => untracked(() => projectOfRow({ summary: r, body: r }, projectList(projectRows(), undefined))?.name);
  // the toast said for each task (its id), so opening the task takes it away
  const toasts = new Map<string, string>();
  let first = true; // the first pass: say 0 once when there are no rows at all
  const target = (key: EntityKey): Target => ({ to: 'main', main: { kind: 'task', id: key as string as SessionId } });
  // a crew member's name, from the crew's rows (`{id, name, body}`)
  const member = (id: string): string | undefined => {
    const r = untracked(() => (client.entities.list<{ id: string; name?: string; body?: { name?: string } }>('crew_member')() as readonly { id: string; name?: string; body?: { name?: string } }[]).find((x) => x.id === id));
    return r?.body?.name ?? r?.name;
  };
  const viewing = (key: EntityKey, row: TaskRow): boolean => {
    const open = d.nav?.();
    const main = open?.main;
    if (!(d.onScreen ?? d.focused)()) return false;
    // the task itself is open, or (a member's job) their thread is (v1: not while it's in view)
    return (main?.kind === 'task' && main.id === (key as string)) || (open?.side?.kind === 'task' && open.side.id === (key as string)) || (!!row.crew?.id && main?.kind === 'crew' && bareId(String(main.id)) === row.crew.id);
  };
  const tell = (key: EntityKey, n: Notice, row: TaskRow): void => {
    if (viewing(key, row)) return;
    const id = d.toast?.show(n.head, { action: { label: t('shell-home.notify.open'), onClick: () => client.navigate({ t: 'openFromToast', target: target(key) }) } });
    if (id !== undefined) toasts.set(String(key), id);
    const on = d.enabled ? d.enabled() : notifyOn(client.entities.peek<SettingRow>('setting', entityKey(client.home, NOTIFY_KEY))?.value);
    // tagged with the task's key (the id the nav opens it by), so opening it takes the note away (below)
    if (on && !d.focused()) void d.platform.notify({ title: n.title, body: n.body, tag: String(key), target: target(key) });
  };
  // read without tracking: a row's effect must not wake for every other row
  const siblings = (): TaskRow[] => untracked(() => (client.entities.list<unknown>(SESSION)() as unknown[]).map(flatRow).filter((r): r is TaskRow => r !== undefined));
  // the notice for a finished row as it stands now (a held one is said later: a follow-up set as it ended changes its words)
  const again = (r: TaskRow): Notice | null => noticeFor({ ...r, state: 'running' }, r, { siblings: r.groupId ? siblings() : [], t, member, project });
  const follow = (key: EntityKey): void => {
    const cell = { prev: flatRow(client.entities.peek<unknown>(SESSION, key)), stop: () => {} };
    cell.stop = effect(() => {
      const next = flatRow(client.entities.row<unknown>(SESSION, key)());
      count(key, next);
      // the first run only records where the row is: a reload doesn't announce every task again
      const prev = cell.prev;
      cell.prev = next;
      if (!next || prev === next) return;
      const held = waiting.get(key);
      if (held && next) {
        // the answer came: said with it (MOB-09); running or asking again: that says it instead
        if (next.state === 'running' || asking(next)) unhold(key);
        else if (next.preview) {
          unhold(key);
          untracked(() => tell(key, { ...(again(next) ?? held.n), body: next.preview ?? '' }, next));
        }
      }
      const n = noticeFor(prev, next, { siblings: next.groupId ? siblings() : [], t, member, project });
      if (!n) return;
      // R3-10: a run's end can come before its answer's preview (the notification said "Ready for review"): it waits a
      // moment for the answer, then says it without
      if (!n.asks && !next.preview && !next.goal) return void hold(key, n, next);
      untracked(() => tell(key, n, next)); // what is open is read, not followed
    });
    rows.set(key, cell);
  };
  const stopAll = effect(() => {
    const keys = new Set(client.entities.keys(SESSION)());
    // untracked: a row's effect made here must not belong to this one (it would end on the next key change)
    untracked(() => {
      for (const [k, c] of rows) if (!keys.has(k)) (c.stop(), rows.delete(k), count(k, undefined));
      for (const k of keys) if (!rows.has(k)) follow(k);
      if (first && told < 0) count('' as EntityKey, undefined);
      first = false;
    });
  });
  const offOpen = d.platform.onOpen((to) => client.navigate({ t: 'openFromToast', target: to }));
  // a task you open (or come back to, open) has been seen: its note in the system tray goes too
  const nav = d.nav;
  const clearOpen = (main: Nav['main'] | undefined): void => {
    if (main?.kind !== 'task') return;
    void d.platform.clearNote?.(String(main.id))?.catch(() => {});
    // and its toast, said while wisp was behind (R3-06: its notification opened it, and "… is ready · Open" sat under it)
    const id = toasts.get(String(main.id));
    toasts.delete(String(main.id));
    if (id !== undefined) d.toast?.dismiss(id);
  };
  let shown: string | undefined; // the task open now: a side or an overlay opening over it clears nothing again
  const stopClear = nav
    ? effect(() => {
        const main = nav().main;
        const id = main.kind === 'task' ? String(main.id) : undefined;
        if (id === shown) return;
        shown = id;
        untracked(() => clearOpen(main));
      })
    : () => {};
  const offResume = nav ? d.platform.onResume(() => clearOpen(untracked(nav).main)) : () => {};
  return () => {
    stopAll();
    offOpen();
    stopClear();
    offResume();
    for (const c of rows.values()) c.stop();
    rows.clear();
    waits.dispose();
    waiting.clear();
    if (live.size > 0) d.onWatching?.(0); // this computer's notifier is gone: nothing is watched for it now
    live.clear();
  };
}

