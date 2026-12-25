// AtWork: a task, a step or a control is at work (ADR-0236): a circle half full, the same as the native app's.
// It says a state among other states (a tick, a cross), so it stands where their sign would; next to words that already
// say it, it isn't drawn. It turns over every 2.4 s (ADR-0240), all of them together.
import type { JSX } from 'solid-js';
import { flag, type KitProps } from '../core/props.ts';
import '../css/at-work.css';

export interface AtWorkProps extends KitProps {
  /** waiting on you: a full amber dot */
  readonly waiting?: boolean;
  /** stopped (failed, idle): the circle empty */
  readonly still?: boolean;
  /** what it's doing, for a screen reader; without it the mark is decoration */
  readonly label?: string;
}

/** Each starts from the page's own beginning, not its own: a row that came later turns with the others. */
const together = (e: AnimationEvent & { currentTarget: Element }): void => {
  for (const a of e.currentTarget.getAnimations()) a.startTime = 0;
};

export function AtWork(props: AtWorkProps): JSX.Element {
  return (
    <svg
      id={props.id}
      viewBox="0 0 24 24"
      data-kit="at-work"
      data-part={props.part ?? 'ui.at-work'}
      data-waiting={flag(props.waiting)}
      data-still={flag(props.still)}
      role={props.label ? 'img' : undefined}
      aria-label={props.label}
      aria-hidden={props.label ? undefined : 'true'}
      onAnimationStart={together}
    >
      <circle data-kit="at-work-ring" cx="12" cy="12" r="7.5" />
      <path data-kit="at-work-half" d="M12 4.5a7.5 7.5 0 0 1 0 15z" />
    </svg>
  );
}
