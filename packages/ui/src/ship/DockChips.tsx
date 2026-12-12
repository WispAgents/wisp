// DockChips: a task's PRs and runs as one line on a phone's reply box (owner's pick B, 2026-12-12,
// design/mockups/ship-dock-group.html): each a small chip in its tone (mark + short label), what doesn't fit as `+N`,
// one action at the end (Merge). The whole line but the action is one tap target that opens them all.
import { For, Show, type JSX } from 'solid-js';
import type { Tone } from '@wisp/tokens';
import { flag, type KitProps } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import type { IconName } from '../content/icons.ts';
import '../css/ship.css';

export interface DockChip {
  readonly id: string;
  readonly label: string;
  readonly icon: IconName;
  readonly tone: Tone;
  /** Never cut (a PR's `#812`): the other chips' labels give way first. */
  readonly whole?: boolean | undefined;
}

export interface DockChipsProps extends KitProps {
  /** The tap target's accessible name: what opens (`PR #812, 3 runs`). */
  readonly label: string;
  readonly chips: readonly DockChip[];
  /** How many more are behind the tap: drawn as `+N`. */
  readonly more?: number;
  /** One control after the line (Merge); its clicks don't open the line. */
  readonly action?: JSX.Element;
  readonly onOpen: () => void;
}

export function DockChips(props: DockChipsProps): JSX.Element {
  const part = (): string => props.part ?? 'ui.dock-chips';
  return (
    <div id={props.id} data-kit="dock-chips" data-part={part()}>
      <button type="button" data-kit="dock-chips-hit" data-part={`${part()}.hit`} aria-label={props.label} aria-haspopup="dialog" onClick={() => props.onOpen()}>
        <For each={props.chips}>
          {(c) => (
            <span data-kit="dock-chip" data-part={`${part()}.chip`} data-tone={c.tone} data-whole={flag(c.whole)}>
              <Icon name={c.icon} size="sm" />
              <span data-kit="dock-chip-label" data-text="control">{c.label}</span>
            </span>
          )}
        </For>
        <Show when={(props.more ?? 0) > 0}>
          <span data-kit="dock-chip" data-part={`${part()}.more`} data-more="" data-text="control">{`+${props.more ?? 0}`}</span>
        </Show>
      </button>
      <Show when={props.action}>
        <span data-kit="dock-chips-action">{props.action}</span>
      </Show>
    </div>
  );
}
