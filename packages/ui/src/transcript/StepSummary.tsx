// StepSummary: what a timeline step's row says after its label (TimelineStep's `summary`): a hand-off's subagents'
// faces, how they stand and how long. One line; at a narrow width the faces go first, then the time. Its CSS loads
// with it, so the first screen doesn't pay for it.
import type { JSX } from 'solid-js';
import type { KitProps, PartName } from '../core/props.ts';
import '../css/step-summary.css';

export function StepSummary(props: KitProps & { readonly children?: JSX.Element }): JSX.Element {
  const part = (): PartName => props.part ?? 'ui.timeline.step.summary';
  return (
    <span data-kit="timeline-summary" data-part={part()}>
      {props.children}
    </span>
  );
}
