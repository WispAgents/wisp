// The check-in strip's component (the kit's CheckInRun), loaded the first time a task has a run of the agent's own
// check-ins, into one signal for every turn: a turn made while it loads draws it as it lands (check-ins.ts).
import { createRoot, createSignal } from 'solid-js';
import { loadCheckInRun, type CheckInRunProps } from '@wisp/ui';
import type { Component } from 'solid-js';

const [comp, setComp] = createRoot(() => createSignal<Component<CheckInRunProps> | undefined>());

/** The strip's component once loaded; a read before then asks for it (the browser loads its chunk once). */
export function checkInStrip(): Component<CheckInRunProps> | undefined {
  const c = comp();
  if (c === undefined) void loadCheckInRun().then((x) => setComp(() => x));
  return c;
}
