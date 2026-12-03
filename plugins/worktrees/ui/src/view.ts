// The Done folders dialog's params and title (the overlay view `worktrees.folders`): read eagerly by the shell,
// so they're here and the dialog itself loads on first use.
import { t, type Key, type Vars } from './i18n.ts';

export interface DoneParams {
  /** the task marked done: its entity key (`<peer>:<id>`) */
  readonly key: string;
  /** Remove took the clean ones: these hold work */
  readonly only: boolean;
  /** how many rows (the title's count, the placeholders) */
  readonly n: number;
  /** how many of them are sandboxes (Delete its sandbox? rather than Remove its worktree?) */
  readonly sb: number;
}

export function parseDone(p: unknown): DoneParams {
  const o = (p ?? {}) as Partial<DoneParams>;
  if (typeof o.key !== 'string' || !o.key.includes(':')) throw new Error('worktrees.folders: no task');
  const n = typeof o.n === 'number' && o.n > 0 ? o.n : 1;
  return { key: o.key, only: o.only === true, n, sb: typeof o.sb === 'number' && o.sb > 0 ? Math.min(o.sb, n) : 0 };
}

/** The title for `n` rows, `sb` of them sandboxes: Remove its worktree? / Remove its 3 worktrees? / Delete its sandbox? /
 *  Remove its worktrees and sandbox?, or, when Remove already took the clean ones, This worktree holds work and the like. */
const TITLES = {
  ask: { folders: 'worktrees.folders.ask', sandbox: 'worktrees.folders.ask.sandbox', both: 'worktrees.folders.ask.both' },
  holds: { folders: 'worktrees.folders.holds', sandbox: 'worktrees.folders.holds.sandbox', both: 'worktrees.folders.holds.both' },
} as const satisfies Record<'ask' | 'holds', Record<'folders' | 'sandbox' | 'both', Key>>;

export function titleOf(n: number, sb: number, only: boolean): { readonly key: Key; readonly vars: Vars } {
  const kind = sb === 0 ? 'folders' : sb === n ? 'sandbox' : 'both';
  return { key: TITLES[only ? 'holds' : 'ask'][kind], vars: { count: n } };
}

export const doneTitle = (p: DoneParams): string => {
  const x = titleOf(p.n, p.sb, p.only);
  return t(x.key, x.vars);
};
