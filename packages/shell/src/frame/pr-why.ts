// A finished task whose open PR wants you, in Home's words: Home's Needs you says why it's back (owner, 2026-12-12).
// Its own module: its strings are Home's (i18n/home.ts), and rows-view loads on every screen.

import type { SessionRow } from '../rows.ts';
import type { ShellContext } from '../contract.ts';
import type { Tone } from './rows-view.ts';
import '../i18n/home.ts';

const obj = (v: unknown): Record<string, unknown> | undefined => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : undefined);

/** A finished task whose open PR wants you says why in its state's place (Home's Needs you, owner 2026-12-12): what
 *  `shipNeedsYou` moved it back for, rather than a bare Finished. Conflicts first, as ship's pill (`prWhy`). */
export function prWhyOf(s: SessionRow, t: ShellContext['t']): { label: string; tone: Tone } | undefined {
  const p = obj((s.summary as Record<string, unknown>)['pr']);
  if (s.state !== 'review' || p?.['state'] !== 'OPEN') return undefined;
  if (p['conflict'] === true) return { label: t('shell.home.pr.conflicts'), tone: 'bad' };
  const fail = obj(p['checks'])?.['fail'];
  if (typeof fail === 'number' && fail > 0) return { label: t('shell.home.pr.failing'), tone: 'bad' };
  return p['review'] === 'CHANGES_REQUESTED' ? { label: t('shell.home.pr.changes'), tone: 'warn' } : undefined;
}
