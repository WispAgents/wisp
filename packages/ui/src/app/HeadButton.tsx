// A plugin's button in the task's head (`shell.task:head`). Its own file with its own stylesheet (head-button.css):
// only a plugin's lazy head extension draws it, so neither is in the first page (ADR-0011).
import type { JSX } from 'solid-js';
import { Icon } from '../content/Icon.tsx';
import type { IconName } from '../content/icons.ts';
import '../css/head-button.css';

/** A plugin's button in the task's head (`shell.task:head`), as the head's actions look (Ship): an icon and its words
 *  (`text`) in a box, the words folding into the tooltip (`label`) when the pane is narrow; pressed while what it opens
 *  is open (Design mode's Design, ADR-0182). */
export function HeadButton(props: {
  readonly icon: IconName;
  /** its words, shown while there's room */
  readonly text: string;
  /** what it does, in full: the tooltip and its accessible name */
  readonly label: string;
  readonly pressed?: boolean;
  readonly part?: `${string}.${string}`;
  readonly onClick: () => void;
}): JSX.Element {
  return (
    <button type="button" data-kit="head-act" data-boxed="" data-part={props.part} aria-label={props.label} title={props.label} aria-pressed={props.pressed === true} onClick={() => props.onClick()}>
      <Icon name={props.icon} />
      <span data-text="control">{props.text}</span>
    </button>
  );
}
