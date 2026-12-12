// A PR's tone as the kit colours it: state colours only (design/ui.md), one map for the row, the
// pill and the pane's chips.

import type { PrTone } from './model/pr.ts';
import type { RunTone } from './model/runs.ts';

export const TONE = { fail: 'bad', pending: 'warn', pass: 'good', merged: 'accent', closed: 'neutral' } as const satisfies Record<PrTone, string>;
export const TONE_ICON = { fail: 'x', pending: 'clock', pass: 'check', merged: 'merge', closed: 'x' } as const satisfies Record<PrTone, string>;

/** A GitHub Actions run's tone (ADR-0176): the Runs card, the row's chip, a run link's chip. Its mark is always `play`
 *  in that tone: a state mark (the clock) read as the PR card's own. */
export const RUN_TONE = { fail: 'bad', pending: 'warn', pass: 'good', neutral: 'neutral' } as const satisfies Record<RunTone, string>;
