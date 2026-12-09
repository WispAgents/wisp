// An app's wisp.* calls, answered for whichever frame shows it: a pane pinned on Home or beside a task, My Stuff's app
// window on the desktop, the phone's full-screen app. pane.js in the frame posts each call to the page around it; this
// answers with paneHost (panes/host.ts): checked against what you allowed, a write held to six a minute and sent only
// after your click on its card. Before this only pinned panes answered, so an app opened anywhere else (Agent board on
// the phone, in the desktop's window) waited for good on its first wisp.tasks.list(). Opened, not pinned, its first
// call you haven't allowed yet asks you once with the Allow card pinning shows; no, and it's refused in pane.js's words.
import { createEffect, createSignal, on, onCleanup } from 'solid-js';
import { computed, type EntityKey, type PluginClient } from '@wisp/client';
import { projectList, projectOf, useShell } from '@wisp/shell';
import { useSignal, type AppFrameController } from '@wisp/ui';
import { followJob, grantOf, launchTask, markDone, planWindows, savedProfiles } from '../commands.ts';
import { askFirst, defaultsFrom, type LaunchDefaults } from './grant.ts';
import type { Entry } from '../items.ts';
import { answer, contextEvent, failure, readFrameMessage, tasksEvent } from './bridge.ts';
import { paneHost } from './host.ts';
import { lightAccounts, type BudgetAgent } from './usage.ts';
import { taskOfRow, type SessionLike } from './rows.ts';
import { pinsOf } from '../pins.tsx';
import { stuffState } from '../state.ts';
import type { CrewRow, Item, PaneWhere, TaskRow } from '../types.ts';
import '../i18n/lazy.ts';

/** Where the app is shown: pinned (`home`, `task`), or opened (`window`: My Stuff's window, the phone's app screen). */
export type BridgeWhere = PaneWhere | 'window';

export interface AppBridge {
  /** the frame's onMessage */
  readonly onMessage: (data: unknown, reply: (message: unknown) => void) => void;
  /** the frame's controller: what the page posts to it (wisp.context, the tasks it watches) */
  readonly controller: (c: AppFrameController) => void;
}

export interface BridgeOptions {
  readonly client: PluginClient;
  readonly entry: () => Entry;
  readonly where: BridgeWhere;
  /** the task a pane beside a task sits by */
  readonly task?: () => string | undefined;
  readonly tasks: () => readonly TaskRow[];
  /** pinned: still pinned there (a write after its card goes only while it is); opened: true while it's open */
  readonly live: () => boolean;
}

export function useAppBridge(o: BridgeOptions): AppBridge {
  const c = o.client;
  const shell = useShell();
  const say = (k: string, v?: Readonly<Record<string, string | number>>): string => c.t(k, v);
  const pins = pinsOf(c);
  // what the server granted on your Allow, laid over the row until its sync carries it (the command answers first)
  let granted: readonly string[] = [];
  const it = (): Item => {
    const x = o.entry().it;
    const more = granted.filter((u) => !(x.allowed ?? []).includes(u));
    return more.length ? { ...x, allowed: [...(x.allowed ?? []), ...more] } : x;
  };
  const key = (): EntityKey => o.entry().key;
  const theme = useSignal(shell.theme.resolved);
  const opened = o.where === 'window';
  let frame: AppFrameController | undefined;
  const post = (m: unknown): void => frame?.post(m);
  const context = (): void => post(contextEvent({ where: o.where, task: o.where === 'task' ? (o.task?.() ?? null) : null, theme: theme() === 'dark' ? 'dark' : 'light' }));
  createEffect(on([theme, () => o.task?.()], context, { defer: true }));
  const taskRow = (): TaskRow | null => {
    const id = o.task?.();
    return id ? (o.tasks().find((s) => s.id === id) ?? null) : null;
  };
  // wisp.on('tasks'): what changed, at most every 300 ms, its timer in this frame's own scope (unpinning, closing the
  // window or leaving the page frees it)
  const [watching, setWatching] = createSignal(false);
  const scope = c.scope.child('stuff.pane');
  onCleanup(() => {
    scope.dispose();
    frame = undefined;
  });
  let soon: (() => void) | undefined;
  createEffect(
    on(o.tasks, (list) => {
      if (!watching()) return;
      soon?.();
      soon = scope.timeout(300, () => post(tasksEvent(list.map((s) => ({ id: s.id, title: s.title, state: s.state, updatedAt: s.updatedAt })))));
    }),
  );
  const host = paneHost({
    item: it,
    pinned: o.live,
    grant: () => c.run(grantOf, { key: key(), id: it().id }),
    // v1 paneCard: with a dialog of yours open, the pane can ask again later (opening over it would replace it). An
    // opened app sits in a dialog of its own: the card goes over that one
    card: (card) =>
      new Promise((done, refuse) => {
        if (document.querySelectorAll('[data-kit="dialog"]').length > (opened ? 1 : 0)) return refuse(new Error(say('stuff.pane.dialogOpen')));
        const st = stuffState(c);
        st.setModal({ kind: 'card', head: card.head, rows: card.rows, prompt: card.prompt, done: (yes) => (st.setModal(undefined), done(yes)) });
      }),
    tasks: o.tasks,
    crew: () => (c.entities.list<CrewRow & { body?: CrewRow }>('crew_member')() ?? []).map((m) => ({ ...(m.body ?? {}), ...m }) as CrewRow),
    usage: () => usageNow(c, shell.harnesses()()),
    project: (name) => {
      const p = projectList(c.entities.list<unknown>('project')(), undefined).find((x) => x.name === name || x.id === name);
      return p ? { name: p.name, path: p.path } : undefined;
    },
    // your saved defaults (the `default` agent profile), as New task sends them; no mode saved: Full auto (v1 DEFAULT_MODE)
    defaults: () => savedDefaults(c, shell.harnesses()()),
    told: (text) => void shell.toast.show(text),
    harnessName: (a) => shell.harnesses()().find((h) => h.id === a)?.name ?? a ?? '',
    launch: (body) => c.run(launchTask, { peer: c.home, body }).then((r) => o.tasks().find((s) => s.id === r.id) ?? ({ id: r.id, title: r.title ?? String(body['prompt'] ?? ''), state: 'running' } as TaskRow)),
    followUp: (id, text) => c.run(followJob, { key: `${c.home}:${id}` as EntityKey, sessionId: id, text }).then(() => undefined),
    done: (id) => c.run(markDone, { key: `${c.home}:${id}` as EntityKey, id }).then(() => undefined),
    watch: () => setWatching(true),
    now: () => Date.now(),
    t: say,
  });
  // opened, not pinned: the first call it isn't allowed yet asks you, once, with pinning's Allow card (as a dialog over
  // the app's); the calls behind it wait for your answer, then paneHost checks the grant as always
  let asked: Promise<boolean> | undefined;
  const ask = (method: string): Promise<boolean> | undefined => {
    if (!opened || (!asked && !askFirst(it(), method))) return asked;
    asked ??= pins.allow(key(), it(), taskRow(), undefined, true).then(async (yes) => {
      if (yes) granted = (await c.run(grantOf, { key: key(), id: it().id }).catch(() => ({ allowed: [] as string[] }))).allowed;
      return yes;
    });
    return asked;
  };
  const onMessage = (data: unknown, reply: (m: unknown) => void): void => {
    const m = readFrameMessage(data);
    if (!m) return;
    if (m.kind === 'hello') return context();
    const first = ask(m.method);
    (first ? first.then(() => host.call(m.method, m.args)) : host.call(m.method, m.args)).then(
      (r) => reply(answer(m.id, r)),
      (e: unknown) => reply(failure(m.id, e instanceof Error ? e.message : String(e))),
    );
  };
  return {
    onMessage,
    controller: (x) => {
      frame = x;
    },
  };
}

/** The runtime's task rows, as an app's calls read them (cached per server row object so streaming only maps the
 *  changed row). Mounted only while an app is pinned or open, never across 5k sessions otherwise. */
export function useTasks(c: PluginClient): () => readonly TaskRow[] {
  const rows = c.entities.list<SessionLike>('session');
  const projects = c.entities.list<unknown>('project');
  let lastPs: unknown;
  let cache = new WeakMap<SessionLike, TaskRow | undefined>();
  const list = computed(() => {
    const rawPs = projects();
    if (rawPs !== lastPs) {
      lastPs = rawPs;
      cache = new WeakMap();
    }
    const ps = projectList(rawPs, undefined);
    const out: TaskRow[] = [];
    for (const r of rows()) {
      let mapped = cache.get(r);
      if (mapped === undefined && !cache.has(r)) {
        mapped = taskOfRow(r, (cwd) => projectOf(cwd, ps)?.name);
        cache.set(r, mapped);
      }
      if (mapped) out.push(mapped);
    }
    return out;
  });
  return useSignal(list);
}

/** wisp.usage.accounts(): each harness's plan windows (budget.view), light. */
async function usageNow(c: PluginClient, harnesses: readonly { id: string; name: string }[]): Promise<unknown> {
  const agents: BudgetAgent[] = [];
  for (const h of harnesses) {
    const plans = await c.run(planWindows, { peer: c.home, agent: h.id }).catch(() => []);
    const list = Array.isArray(plans) ? (plans as { account: string; windows?: { id: string; label: string; used: number; resetsAt?: number | null; ms?: number | null }[] }[]) : [];
    agents.push({
      id: h.id,
      name: h.name,
      available: true,
      budget: list.map((p) => ({ account: p.account, windows: (p.windows ?? []).map((w) => ({ id: w.id, label: w.label, used: w.used, resetsAt: w.resetsAt ?? null, ...(w.ms ? { ms: w.ms } : {}) })) })),
    });
  }
  return lightAccounts(agents, Date.now());
}

/** Your saved launch defaults (v1 launchDefaults), read from the agent profiles and the worktree setting. */
async function savedDefaults(c: PluginClient, harnesses: readonly { id: string }[]): Promise<LaunchDefaults> {
  const list = await c.run(savedProfiles, { peer: c.home }).catch(() => []);
  const worktree = c.entities.peek<{ value?: unknown }>('setting', `${c.home}:worktrees.worktree` as never)?.value;
  return defaultsFrom(list, worktree, harnesses[0]?.id);
}
