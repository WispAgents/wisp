// What the task head's Changes +n −n says (git's count of the task's worktree against its base): read off the task's
// row (`summary.changed`, written by wisp.ship whenever the worktree changes), so it shows with the row and never waits
// on a read of the page's own. And the task's worktree folder, for the side panel's Changes and Shell.

type Wt = { path?: string; cwd?: string; baseRef?: string; base?: string };
interface Row {
  readonly body?: unknown;
  readonly summary: Record<string, unknown>;
}

export interface Changed {
  readonly files: number;
  readonly plus: number;
  readonly minus: number;
}

const NONE: Changed = { files: 0, plus: 0, minus: 0 };
const count = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) && v > 0 ? Math.floor(v) : 0);

/** The row's figures: none while the task has no worktree, its worktree holds nothing or is gone, or no plugin counts it. */
export function changedOf(r: Row | undefined): Changed {
  if (!r || !worktreePath(r)) return NONE;
  const c = r.summary['changed'];
  if (!c || typeof c !== 'object') return NONE;
  const { files, plus, minus } = c as Record<string, unknown>;
  return count(files) > 0 ? { files: count(files), plus: count(plus), minus: count(minus) } : NONE;
}

/** The task's worktree folder, or '' when it has none (a task in its project's folder). */
export function worktreePath(r: Row | undefined): string {
  if (!r) return '';
  const wt = wtOf(r);
  return String(wt?.path ?? wt?.cwd ?? '');
}

function wtOf(r: Row): Wt | undefined {
  const body = (r.body ?? {}) as { ext?: Record<string, Wt | undefined> };
  return body.ext?.['wisp.worktrees'] ?? (r.summary['worktree'] as Wt | undefined);
}
