// A lead's subagents pill (owner 2026-12-11). Off the first screen: shell-list's SubsToggle loads it, with its CSS,
// only for a row whose task delegated subagents (ADR-0011's budgets: the list's first paint doesn't carry it).
import type { JSX } from 'solid-js';
import { type PartName } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import '../css/subs-pill.css';

/** A lead's subagents on its row (owner 2026-12-11): the fork mark, how many, and a chevron that turns when they show
 *  beneath. Its own button inside the row: a click folds the list and never opens the task. */
export function SubsPill(props: { readonly n: number; readonly open: boolean; readonly live?: boolean; readonly title: string; readonly onToggle: () => void; readonly part?: PartName }): JSX.Element {
  return (
    <button
      type="button"
      data-kit="it-pill"
      data-part={props.part ?? 'card.subs'}
      data-subs=""
      data-open={props.open ? '' : undefined}
      data-live={props.live ? '' : undefined}
      aria-expanded={props.open}
      aria-label={props.title}
      title={props.title}
      onClick={(e) => {
        e.stopPropagation();
        props.onToggle();
      }}
      onPointerDown={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') e.stopPropagation();
      }}
    >
      <Icon name="fork" />
      <span data-kit="subs-n">{props.n}</span>
      <Icon name="chevron" />
    </button>
  );
}
