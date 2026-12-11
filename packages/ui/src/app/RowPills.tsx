// Feed-row pills shared by TaskCard and shell-list's TaskRow (split out of Card.tsx so first-screen TaskList
// doesn't pull TaskCard into the initial bundle when the fallback SidebarList is lazy-loaded).
import { Show, type JSX } from 'solid-js';
import { type PartName } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';

export type CardStatus = 'done' | 'info' | 'warn' | 'bad' | 'live';

/** v1 goal.js ring(): a track, the progress arc and a centre dot, 14 px. */
function Ring(props: { readonly progress: number }): JSX.Element {
  const r = 7 - 1.6;
  const c = 2 * Math.PI * r;
  return (
    <svg data-kit="g-ring" width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
      <circle cx="7" cy="7" r={r} data-kit="g-ring-bg" />
      <circle cx="7" cy="7" r={r} data-kit="g-ring-fg" stroke-dasharray={c.toFixed(2)} stroke-dashoffset={(c * (1 - Math.min(props.progress, 99) / 100)).toFixed(2)} transform="rotate(-90 7 7)" />
      <circle cx="7" cy="7" r="2" data-kit="g-ring-dot" />
    </svg>
  );
}

/** v1 feed.css .pill in a feed row (split.css #feed .it-side .pill): the state's dot and word, 19px, no fill. */
export function RowPill(props: { readonly tone?: CardStatus | 'neutral'; readonly label: string; readonly title?: string; readonly part?: PartName; readonly dot?: boolean }): JSX.Element {
  return (
    <span data-kit="it-pill" data-part={props.part ?? 'card.status'} data-tone={props.tone} title={props.title}>
      <Show when={props.dot !== false}>
        <i />
      </Show>
      {props.label}
    </span>
  );
}

/** v1 goal.js goalPill(): the ring filling with the last check's progress, and the round. */
export function GoalPill(props: { readonly n: number; readonly progress: number; readonly title: string; readonly paused: boolean; readonly part?: PartName }): JSX.Element {
  return (
    <span data-kit="it-pill" data-part={props.part ?? 'card.goal'} data-goal={props.paused ? 'paused' : 'on'} title={props.title}>
      <Ring progress={props.progress} />
      <span data-kit="gp-n">{props.n}</span>
    </span>
  );
}

/** v1 overlaps.js overlapPill() in the sidebar: the merge mark and how many other tasks touch the same files. */
export function OverlapPill(props: { readonly n: number; readonly title: string; readonly part?: PartName }): JSX.Element {
  return (
    <span data-kit="it-pill" data-part={props.part ?? 'card.overlap'} data-overlap="" title={props.title}>
      <Icon name="merge" />
      <Show when={props.n > 1}>
        <span data-kit="ov-n">×{props.n}</span>
      </Show>
    </span>
  );
}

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
