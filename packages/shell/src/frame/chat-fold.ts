// Chat mode's turns on opening a task (task-place.ts): the latest few laid out, the rest behind Show N earlier turns.
import { foldedFrom } from './rows-view.ts';

/** v1 turns.js VISIBLE_TURNS: the turns Chat mode lays out on opening a task; also runtime's WHOLE_TURNS, the turns
 *  its window sends whole (turn_window.rs), so what shows is what came whole. */
export const VISIBLE_TURNS = 8;

/** Chat mode's turns (v1 turns.js renderBody): the latest VISIBLE_TURNS, the older ones behind "Show N earlier turns"
 *  (`earlier`), all once `all`. Every turn of a 250-turn task was laid out on each open, its stubs' whole prompts
 *  with them. `from` keeps the turn being read shown as turns land (F-page-44). None go to the ledger (`hidden`). */
export function chatFold<T extends { readonly id: string }>(
  turns: readonly T[],
  from: string | undefined,
  all: boolean,
  keep = VISIBLE_TURNS,
): { hidden: 0; shown: readonly T[]; earlier: number } {
  const f = foldedFrom(turns, all, from, keep);
  return { hidden: 0, shown: f.shown, earlier: f.hidden };
}

/** The shown turns built so far on opening a task (task-place.ts): the latest `n` of them. A long task's turns were
 *  all built in the frame after the click (12k nodes, one ~460 ms frame at 4× CPU for 8 turns and 84 subagents) while
 *  only the latest is on screen; the earlier ones are built one per task after it. The same array when all are. */
/** The stage after `stage` with `shown` turns to build: one more, and whole (∞) once they all are, so a turn landing
 *  later (a follow-up) is added to the page rather than pushing the earliest built one off it. */
export const stageAfter = (stage: number, shown: number): number => (stage + 1 >= shown ? Number.POSITIVE_INFINITY : stage + 1);

export function stagedOf<T>(shown: readonly T[], n: number): readonly T[] {
  return n >= shown.length ? shown : shown.slice(shown.length - Math.max(1, n));
}
