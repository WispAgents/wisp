// OneTimeCode: a code the user matches on another screen (a device sign-in's `ABCD-EFGH`): large, mono and on its own
// line, so it reads at a glance beside the same code on the grid's page (R1-12: it was small, inline with the status).
import type { JSX } from 'solid-js';
import type { KitProps } from '../core/props.ts';

export interface OneTimeCodeProps extends KitProps {
  /** the code; '…' (or nothing) while it is being asked for */
  readonly code: string | undefined;
}

export function OneTimeCode(props: OneTimeCodeProps): JSX.Element {
  return (
    <div id={props.id} data-kit="one-time-code" data-part={props.part ?? 'ui.one-time-code'} data-pending={props.code ? undefined : ''} aria-live="polite">
      {props.code || '…'}
    </div>
  );
}
