// `shell.turn:step` (a plugin drawing a turn's step in the shell's place): its own module, so only the task view's
// chunk carries it, not the first screen's.
import { Show, type JSX } from 'solid-js';
import type { TurnStepRef } from './contract.ts';
import { Loaded, useFirst, type Scoped } from './slot.tsx';

/** A turn's steps through `shell.turn:step` (the turn's key as `id`): the first extension whose `if` holds for a step
 *  draws it; none, or its code still loading, and the shell's own step stays (nothing blank while it loads). */
export function useStepView(id: string): (step: () => TurnStepRef, fallback: () => JSX.Element) => JSX.Element {
  const first = useFirst('shell.turn:step');
  return (step, fallback) => {
    const s: Scoped = { id, step };
    const pick = first(s);
    return (
      <Show when={pick()} keyed fallback={fallback()}>
        {(ext) => <Loaded ext={ext} loading={fallback()} s={s} />}
      </Show>
    );
  };
}
