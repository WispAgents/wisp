// New task's pill while its text is for someone else's run (v1 launcher.js crewRun): `@Ada …` is Ada's job, so the
// pill shows her harness, model and thinking level, and a pick there is for that job only (never kept as New task's).
// Pure: the sources and the client come in.
import type { PluginClient } from '@wisp/client';
import type { PromptSourceDef, RunFor } from '../contract.ts';

/** A run as the pill shows it: who it's for, on what, and the model's name for the pill. */
export interface PickedRun extends RunFor {
  readonly modelLabel?: string;
}

/** Whose run the box's stored text goes to: the first New task source that says, else none. */
export function runForText(sources: readonly PromptSourceDef[], text: string, client: PluginClient): RunFor | undefined {
  for (const s of sources) {
    if (!s.runFor || !(s.where ?? ['home']).includes('home')) continue;
    const r = s.runFor(text, { client });
    if (r) return r;
  }
  return undefined;
}

/** What the pill shows for `addressed`: the pick made for them while they were addressed, else their own run. */
export const shownRun = (addressed: RunFor | undefined, picked: PickedRun | undefined): PickedRun | undefined =>
  addressed && (picked?.key === addressed.key ? picked : addressed);
