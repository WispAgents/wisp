// After Mark done on this client (design/worktrees-on-done.md): the folders the task and what ran under it
// hold. The setting decides (Keep pins them, Remove takes the clean ones), and what's left to decide opens
// the dialog (`worktrees.folders`, an overlay view). The rows are kept here by task, so the dialog opens on
// them without asking again; a dialog restored from the URL asks for them itself.

import { entityKey, homeSetting, signal, subscribe, type EntityKey, type ExtensionId, type PeerId, type PluginClient } from '@wisp/client';
import { doneApply, doneList, dropSandbox, sandboxesOf } from './commands.ts';
import { onDoneOf, sandboxRow, settingPeer, split } from './done-sandbox.ts';
import { newlyDone, planDone, SESSION } from './done.ts';
import { SETTING, type DoneApplyOut, type DoneFolder, type OnDone } from './types.ts';

import { VIEW } from './view-id.ts';

export { VIEW };

export interface Asked {
  readonly folders: readonly DoneFolder[];
  readonly only: boolean;
  /** whose `worktrees.onDone` answered, where Always do this writes it */
  readonly settingPeer: PeerId;
}

/** what each open question is about, by the task's entity key */
export const asked = signal<Readonly<Record<string, Asked>>>({});

export const peerOf = (key: string): PeerId => key.slice(0, key.indexOf(':')) as PeerId;
export const bare = (key: string): string => key.slice(key.indexOf(':') + 1);

const quiet = (p: Promise<unknown>): void => {
  p.catch(() => {}); // a refusal's toast comes from the client's onError
};

/** Resolves once no command of this client still holds the task's Done in flight (or after 10 s). */
function settled(c: PluginClient, key: EntityKey): Promise<void> {
  const holds = (): boolean => c.entities.pending()().some((p) => p.ops.some((o) => o.e === SESSION && o.id === key));
  if (!holds()) return Promise.resolve();
  return new Promise((done) => {
    let stop = (): void => {};
    const cancel = c.scope.timeout(10_000, () => (stop(), done()));
    stop = subscribe(c.entities.pending(), () => {
      if (!holds()) (stop(), cancel(), done());
    });
  });
}

/** The task's rows: its folders (on the task's wisp) and its sandboxes (on this client's own), and the setting that
 *  answers for them. None: neither could be asked (the hourly cleanup still looks at the folders). */
async function rowsNow(c: PluginClient, key: string): Promise<{ folders: DoneFolder[]; onDone: OnDone; settingPeer: PeerId } | undefined> {
  const peer = peerOf(key);
  const [list, sb] = await Promise.all([
    c.run(doneList, { peer, sessionId: bare(key), sizes: false }).catch(() => undefined),
    c.run(sandboxesOf, { peer: c.home, task: key }).then(
      (r) => r.sandboxes ?? [], // an answer with no list has none
      () => [], // no sandboxes here (or wisp.sandbox off): nothing to ask about them
    ),
  ]);
  if (!list && sb.length === 0) return undefined;
  const at = settingPeer(peer, c.home, sb.length);
  const onDone = at === peer && list ? list.onDone : onDoneOf(homeSetting(c, SETTING.onDone)());
  return { folders: [...(list?.folders ?? []), ...sb.map((s) => sandboxRow(s, bare(key)))], onDone, settingPeer: at };
}

/** Remove what the setting or the user picked: folders through worktrees.done.apply, sandboxes through sandbox.drop. */
export function removeRows(c: PluginClient, key: string, rows: readonly DoneFolder[], paths: readonly string[], force: readonly string[] = []): { apply?: Promise<DoneApplyOut>; drops: Promise<number>[] } {
  const { folders, machines } = split(paths, rows);
  const forced = split(force, rows).folders;
  const apply = folders.length ? c.run(doneApply, { peer: peerOf(key), sessionId: bare(key), remove: folders, force: forced }) : undefined;
  const drops = machines.map((machine) => c.run(dropSandbox, { peer: c.home, machine }).then((r) => r.dropped));
  return { ...(apply && { apply }), drops };
}

/** One task this client marked done: answer by the setting, or ask. */
export async function askAbout(c: PluginClient, key: EntityKey): Promise<void> {
  await settled(c, key);
  // the Done was refused (its toast says so) or undone already: nothing to ask
  if ((c.entities.peek<{ state?: string }>(SESSION, key) as { state?: string } | undefined)?.state !== 'done') return;
  const peer = peerOf(key);
  const sessionId = bare(key);
  const now = await rowsNow(c, key);
  if (!now) return;
  const plan = planDone(now.onDone, now.folders);
  // Keep pins folders; a sandbox has no pin, so Keep leaves it (Settings → Sandboxes deletes it later)
  const keep = split(plan.keep, now.folders).folders;
  if (keep.length) quiet(c.run(doneApply, { peer, sessionId, keep, keepTasks: now.folders.filter((f) => keep.includes(f.path)).map((f) => f.task) }));
  if (plan.remove.length) {
    const r = removeRows(c, key, now.folders, plan.remove);
    if (r.apply) quiet(r.apply);
    for (const d of r.drops) quiet(d);
  }
  if (plan.ask.length === 0) return;
  asked({ ...asked(), [key]: { folders: plan.ask, only: plan.only, settingPeer: now.settingPeer } });
  const sb = plan.ask.filter((f) => f.sandbox).length;
  c.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: VIEW as ExtensionId, params: { key, only: plan.only, n: plan.ask.length, sb } } });
}

/** What's in flight at start (restored from disk after a reload): asked about before, so never again. */
export const inFlight = (c: PluginClient): Set<string> => new Set(c.entities.pending()().map((p) => p.mid));

/** Watches this client's commands for a Done, for as long as the plugin's UI is on. `seen`: what was in flight when the
 * plugin started (this module loads apart from the first page, ADR-0011: a Done in between is still asked about). */
export function watchDone(c: PluginClient, seen: Set<string> = inFlight(c)): void {
  for (const key of newlyDone(c.entities.pending()(), seen)) void askAbout(c, key);
  const stop = subscribe(c.entities.pending(), (list) => {
    for (const key of newlyDone(list, seen)) void askAbout(c, key);
  });
  c.scope.add(stop);
}

/** The dialog's rows for a task: kept from the question, or asked again (a dialog restored from the URL). */
export async function rowsFor(c: PluginClient, key: string, only: boolean): Promise<Asked> {
  const have = asked()[key];
  if (have) return have;
  const now = await rowsNow(c, key);
  if (!now) throw new Error('worktrees.folders: nothing to ask about');
  const plan = planDone(only ? 'remove' : 'ask', now.folders);
  return { folders: plan.ask, only, settingPeer: now.settingPeer };
}

/** The question is answered (or closed): its rows go. */
export function forget(key: string): void {
  const { [key]: _gone, ...rest } = asked();
  asked(rest);
}

/** The `setting` row of a wisp, for Always do this (hidden when a formula or plugin locks it). */
export const settingKey = (peer: PeerId, setting: string): EntityKey => entityKey(peer, setting);
