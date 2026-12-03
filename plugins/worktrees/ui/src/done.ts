// Done asks about the worktree (design/worktrees-on-done.md, v1 web/js/features/done-folders.js), as pure
// functions: which tasks this client just marked done, what the setting does with the folders, and what
// each row and the dialog say. The server decides what's safe (wisp-worktrees-core `done`); this decides
// what to ask.

import type { EntityKey, PendingInfo } from '@wisp/client';
import type { Key, Vars } from './i18n.ts';
import type { DoneApplyOut, DoneFolder, OnDone } from './types.ts';
import { isSandbox } from './done-sandbox.ts';
import { titleOf } from './view.ts';
import './i18n/lazy.ts';

// runtime's list row kind (Mark done patches its `/state`), and which commands mark a task done
export { SESSION, newlyDone } from './done-watch.ts';

/** What only the folder holds goes with it; null (git can't tell) counts as holding work. */
export const holdsWork = (f: DoneFolder): boolean => f.only !== 0;

/** The task isn't done any more (Undo, a follow-up, reopened elsewhere): its "Remove its worktree?" goes with it
 *  (audit E #9: it stayed, offering to remove a reopened task's folder). A row not loaded yet says nothing. */
export const undone = (row: { readonly state?: string } | undefined): boolean => row?.state !== undefined && row.state !== 'done';

export interface Plan {
  /** pinned with no question */
  readonly keep: readonly string[];
  /** removed with no question */
  readonly remove: readonly string[];
  /** the rows to ask about, or none */
  readonly ask: readonly DoneFolder[];
  /** `remove` took the clean ones: the dialog asks only about these, which hold work */
  readonly only: boolean;
}

/** The setting's answer (v1 askAboutFolders): ask shows every row; remove takes the clean ones and asks about
 *  the rest; keep pins every one. Nothing on disk: nothing at all. */
export function planDone(setting: OnDone, folders: readonly DoneFolder[]): Plan {
  if (folders.length === 0) return { keep: [], remove: [], ask: [], only: false };
  if (setting === 'keep') return { keep: folders.map((f) => f.path), remove: [], ask: [], only: false };
  if (setting === 'remove') {
    const left = folders.filter(holdsWork);
    return { keep: [], remove: folders.filter((f) => !holdsWork(f)).map((f) => f.path), ask: left, only: left.length > 0 };
  }
  return { keep: [], remove: [], ask: folders, only: false };
}

export interface Said {
  readonly key: Key;
  readonly vars?: Vars;
}

/** The state column, first that applies: what the user weighs before removing it. */
export function stateOf(f: DoneFolder): Said & { readonly warn: boolean } {
  if (f.sandbox) {
    if (f.only === null) return { key: 'worktrees.folders.state.unreachable', warn: true };
    if (f.only === 0) return { key: 'worktrees.folders.state.clean', warn: false };
    return (f.uncommitted ?? 0) > 0 ? { key: 'worktrees.folders.state.uncommitted', vars: { count: f.uncommitted ?? 0 }, warn: true } : { key: 'worktrees.folders.state.not-pushed', warn: true };
  }
  if (f.only === null) return { key: 'worktrees.folders.state.unreadable', warn: true };
  if (f.only > 0) return (f.uncommitted ?? 0) > 0 ? { key: 'worktrees.folders.state.uncommitted', vars: { count: f.uncommitted ?? 0 }, warn: true } : { key: 'worktrees.folders.state.off-branch', warn: true };
  if (f.pr?.state === 'OPEN') return { key: 'worktrees.folders.state.pr-open', vars: { n: f.pr.number }, warn: false };
  if (f.pr?.state === 'MERGED') return { key: 'worktrees.folders.state.pr-merged', vars: { n: f.pr.number }, warn: false };
  if (f.unpushed > 0) return { key: 'worktrees.folders.state.unpushed', vars: { count: f.unpushed }, warn: false };
  return { key: 'worktrees.folders.state.clean', warn: false };
}

/** What ticking a row holding work loses, said under its name; none for a clean one. */
export function losesOf(f: DoneFolder): Said | undefined {
  if (!holdsWork(f)) return undefined;
  if (f.sandbox) {
    if (f.only === null) return { key: 'worktrees.folders.loses.unreachable' };
    return (f.uncommitted ?? 0) > 0 ? { key: 'worktrees.folders.loses.uncommitted', vars: { count: f.uncommitted ?? 0 } } : { key: 'worktrees.folders.loses.not-pushed' };
  }
  if (f.only === null) return { key: 'worktrees.folders.loses.unreadable' };
  return (f.uncommitted ?? 0) > 0 ? { key: 'worktrees.folders.loses.uncommitted', vars: { count: f.uncommitted ?? 0 } } : { key: 'worktrees.folders.loses.off-branch' };
}

/** A row's one status, at its right (v1 .wd-state): what it holds, short, so a phone still has room for its name;
 *  warn once Remove would lose it (a ticked row holding work), what goes said in full as its tip (v1 .wd-loses). */
export function rowStatus(f: DoneFolder, ticked: boolean): Said & { readonly warn: boolean; readonly tip?: Said } {
  const loses = ticked ? losesOf(f) : undefined;
  return { ...stateOf(f), warn: loses !== undefined, ...(loses && { tip: loses }) };
}

/** Clean rows start ticked; one holding work only when you tick it. */
export const initiallyTicked = (folders: readonly DoneFolder[]): string[] => folders.filter((f) => !holdsWork(f)).map((f) => f.path);

/** The rows whose files can be listed: those git named uncommitted paths for. */
export const hasFiles = (f: DoneFolder): boolean => (f.files?.length ?? 0) > 0;

/** Which rows show their files when the dialog opens: the one row holding files, when only one does (most Dones:
 * the task's own folder). With several, each waits for its toggle, so the dialog stays one screen. */
export function initiallyOpen(folders: readonly DoneFolder[]): string[] {
  const with_ = folders.filter(hasFiles);
  return with_.length === 1 && with_[0] ? [with_[0].path] : [];
}

/** The dialog's title and the line under it. */
export function heading(folders: readonly DoneFolder[], only: boolean): { title: Said; hint: Said } {
  const sb = folders.filter(isSandbox).length;
  const title = titleOf(folders.length, sb, only);
  if (only) return { title, hint: { key: 'worktrees.folders.holds.hint' } };
  // a sandbox isn't brought back by a follow-up: the line under the title says what goes with it
  if (sb > 0) return { title, hint: { key: sb === folders.length ? 'worktrees.folders.hint.sandbox' : 'worktrees.folders.hint.both' } };
  const dirty = folders.filter(holdsWork).length;
  return { title, hint: dirty ? { key: 'worktrees.folders.hint.dirty', vars: { count: dirty } } : { key: 'worktrees.folders.hint' } };
}

/** The Remove button: its label for the ticked count, and red once a ticked row holds work. */
export function removeButton(folders: readonly DoneFolder[], ticked: readonly string[]): { label: Said; danger: boolean; disabled: boolean } {
  const n = ticked.length;
  const danger = folders.some((f) => holdsWork(f) && ticked.includes(f.path));
  return { label: n > 1 ? { key: 'worktrees.folders.remove.n', vars: { n } } : { key: 'worktrees.folders.remove' }, danger, disabled: n === 0 };
}

/** What Remove sends: the ticked paths, and of those the ones holding work as `force`. */
export function removal(folders: readonly DoneFolder[], ticked: readonly string[]): { remove: string[]; force: string[] } {
  const remove = folders.filter((f) => ticked.includes(f.path)).map((f) => f.path);
  return { remove, force: folders.filter((f) => holdsWork(f) && remove.includes(f.path)).map((f) => f.path) };
}

/** The toast after an answer: what went (and how much), or what was kept and why. None when there's nothing to say. */
export function outcome(out: DoneApplyOut, folders: readonly DoneFolder[]): { tone: 'success' | 'error'; said: Said; bytes: number } | undefined {
  const one = out.failed[0];
  if (one) {
    const f = folders.find((x) => x.path === one.path);
    return out.failed.length === 1
      ? { tone: 'error', said: { key: 'worktrees.folders.failed.one', vars: { name: f ? f.title || f.branch : one.path, error: one.error } }, bytes: 0 }
      : { tone: 'error', said: { key: 'worktrees.folders.failed.n', vars: { count: out.failed.length, error: one.error } }, bytes: 0 };
  }
  if (out.removed.length === 0) return undefined;
  const bytes = folders.filter((f) => out.removed.includes(f.path)).reduce((n, f) => n + (f.size ?? 0), 0);
  return { tone: 'success', said: { key: bytes ? 'worktrees.folders.removed.size' : 'worktrees.folders.removed', vars: { count: out.removed.length } }, bytes };
}

/** Sizes from the second answer onto the rows, by path (a row it doesn't name keeps what it had). */
export function withSizes(folders: readonly DoneFolder[], sized: readonly DoneFolder[]): DoneFolder[] {
  return folders.map((f) => {
    const s = sized.find((x) => x.path === f.path);
    return s ? { ...f, size: s.size } : f;
  });
}
