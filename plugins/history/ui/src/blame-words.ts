// ⌘K's "who changed it" in words, DOM-free: what a `history.blame` answer says each task did to what was typed.
import { t } from './i18n.ts';
import type { BlameTarget } from './blame-target.ts';
import './i18n/lazy.ts';

/** One task of a `history.blame` answer. */
export interface BlameCard {
  readonly task: string;
  readonly title?: string | null;
  readonly pr?: string | null;
  readonly tracked?: boolean;
  readonly local?: boolean;
  readonly what?: { readonly lines?: number; readonly commit?: string };
}
export interface BlameAnswer {
  readonly kind: string;
  readonly tasks?: readonly BlameCard[];
}

export const say = t as (k: string, v?: Readonly<Record<string, string | number>>) => string;

/** What the task did to the target, in a few words: the row's sub-line. */
export function didWhat(a: BlameAnswer, c: BlameCard, q: BlameTarget): string {
  const lines = c.what?.lines ?? 0;
  if (a.kind === 'pr') {
    const n = q.kind === 'pr' ? q.n : Number(/\/pull\/(\d+)/.exec(c.pr ?? '')?.[1] ?? 0);
    return say('history.blame.pr', { n });
  }
  if (a.kind === 'lines') return say('history.blame.lines', { where: q.kind === 'path' && q.line ? q.line : '', count: lines });
  if (a.kind === 'file') return say('history.blame.file', { count: lines });
  if (a.kind === 'folder') return say('history.blame.folder');
  if (a.kind === 'commits' && c.what?.commit) return say('history.blame.commit', { sha: c.what.commit.slice(0, 7) });
  return say('history.blame.changed');
}

