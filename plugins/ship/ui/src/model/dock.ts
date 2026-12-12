// A phone's one line on the reply box (owner's pick B, 2026-12-12, design/mockups/ship-dock-group.html): the task's PRs
// and the runs it follows as chips, in one tap target that opens them all in a sheet. Pure: the tests give the session.
import type { T } from '../i18n.ts';
import '../i18n/lazy.ts';
import { TONE, TONE_ICON, RUN_TONE } from '../tones.ts';
import type { ShipSession } from '../types.ts';
import { prTone, type PrTone } from './pr.ts';
import { prsOf } from './prs.ts';
import { runsOf, runTone, type RunTone } from './run-match.ts';
import { runLabel } from './runs.ts';

export interface DockItem {
  readonly id: string;
  readonly label: string;
  readonly icon: (typeof TONE_ICON)[PrTone] | 'play';
  readonly tone: (typeof TONE)[PrTone] | (typeof RUN_TONE)[RunTone];
  /** A bare `#812` never cuts; a run's name or another repo's PR gives way first. */
  readonly whole: boolean;
}

export interface DockLine {
  readonly shown: readonly DockItem[];
  /** Behind the tap, drawn as `+N`; never 1 (a lone `+1` takes the room its chip would). */
  readonly more: number;
  /** The tap target's name for a screen reader: `PR #812, 3 runs`. */
  readonly label: string;
  readonly prs: number;
  readonly runs: number;
}

/** Up to this many chips show whole; past it, the first two and `+N`. */
const ALL_UNDER = 3;
const SHOWN = 2;

/** Failed first, then running, then the rest: the red chip never hides behind `+N`. */
const RANK: Readonly<Record<string, number>> = { bad: 0, warn: 1 };
const rank = (i: DockItem): number => RANK[i.tone] ?? 2;

export function dockLine(t: T, s: ShipSession | undefined): DockLine {
  const prs = prsOf(s).map((x, i): DockItem => {
    const tone = prTone(x.pr, i === 0 && s?.pr && x.pr === s.pr ? s.conflictFix : undefined);
    // the task's own repo goes unsaid (`#812`), as on the PR card's chips; another repo's PR says which
    const label = !x.repo || x.repo === s?.project ? `#${x.pr.number}` : `${x.repo} #${x.pr.number}`;
    return { id: x.pr.url || label, label, icon: TONE_ICON[tone], tone: TONE[tone], whole: label.startsWith('#') };
  });
  const runs = [...runsOf(s)]
    .sort((a, b) => b.attachedAt - a.attachedAt)
    .map((r): DockItem => ({ id: `${r.repo}#${r.id}`, label: r.workflow || runLabel(r), icon: 'play', tone: RUN_TONE[runTone(r)], whole: false }));
  // the task's own PR leads (the line reads as the PR's, as before); everything else worst first, newest first within
  const worstFirst = (xs: readonly DockItem[]): DockItem[] => xs.map((x, i) => ({ x, i })).sort((a, b) => rank(a.x) - rank(b.x) || a.i - b.i).map((o) => o.x);
  const [lead, ...rest] = prs;
  const ordered = lead ? [lead, ...worstFirst([...rest, ...runs])] : worstFirst(runs);
  const all = ordered.length <= ALL_UNDER;
  const parts = [prs.length === 1 && prs[0] ? t('wisp.ship.dock.pr', { label: prs[0].label }) : prs.length ? t('wisp.ship.dock.prs', { count: prs.length }) : '', runs.length ? t('wisp.ship.dock.runs', { count: runs.length }) : ''];
  return {
    shown: all ? ordered : ordered.slice(0, SHOWN),
    more: all ? 0 : ordered.length - SHOWN,
    label: parts.filter(Boolean).join(', '),
    prs: prs.length,
    runs: runs.length,
  };
}
