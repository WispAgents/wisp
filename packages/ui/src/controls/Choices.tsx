// ToggleChips and ChoiceTiles (ADR-0168, mock B of design/mockups/vendor-down.html): a set of things you leave in or
// take out (each a chip, ✓ while in), and one pick among a few, each a tile with a second line (its plan left). Native
// controls underneath: buttons with aria-pressed, radios in a fieldset (one tab stop, arrow keys). Both wrap onto a
// second line (design/layout.md §5); a chip's and a tile's own words never wrap.
import { createUniqueId, For, Show, type JSX } from 'solid-js';
import { flag, sub, type KitProps, type PartName } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import '../css/choices.css';

export interface ToggleChip {
  readonly value: string;
  readonly label: string;
  readonly on: boolean;
}

export interface ToggleChipsProps extends KitProps {
  /** what the set is, read out */
  readonly label: string;
  readonly items: readonly ToggleChip[];
  readonly onToggle: (value: string) => void;
  readonly disabled?: boolean;
}

export function ToggleChips(props: ToggleChipsProps): JSX.Element {
  const part = (): PartName => props.part ?? 'ui.toggle-chips';
  return (
    <div id={props.id} role="group" aria-label={props.label} data-kit="toggle-chips" data-layout="wrap" data-part={part()}>
      <For each={props.items}>
        {(c) => (
          <button
            type="button"
            data-kit="toggle-chip"
            data-part={sub(part(), 'chip')}
            aria-pressed={c.on}
            data-on={flag(c.on)}
            title={c.label}
            disabled={props.disabled}
            onClick={() => props.onToggle(c.value)}
          >
            <span data-kit="toggle-chip-mark" aria-hidden="true">
              <Show when={c.on}>
                <Icon name="check" size="xs" />
              </Show>
            </span>
            <span data-kit="toggle-chip-label" data-text="control">
              {c.label}
            </span>
          </button>
        )}
      </For>
    </div>
  );
}

export interface ChoiceTile {
  readonly value: string;
  readonly label: string;
  /** the second line (a model, what its plan has left) */
  readonly hint?: string;
  readonly disabled?: boolean;
}

export interface ChoiceTilesProps extends KitProps {
  /** what is picked, read out as the group's legend (not shown) */
  readonly label: string;
  readonly options: readonly ChoiceTile[];
  readonly value: string | undefined;
  readonly onChange: (value: string) => void;
  readonly disabled?: boolean;
}

export function ChoiceTiles(props: ChoiceTilesProps): JSX.Element {
  const name = `tiles-${createUniqueId()}`;
  const part = (): PartName => props.part ?? 'ui.choice-tiles';
  return (
    <fieldset id={props.id} disabled={props.disabled} data-kit="choice-tiles" data-layout="wrap" data-part={part()}>
      <legend data-kit="choice-tiles-legend">{props.label}</legend>
      <For each={props.options}>
        {(o) => (
          <label data-kit="choice-tile" data-part={sub(part(), 'tile')} data-on={flag(props.value === o.value)} data-disabled={flag(o.disabled)}>
            <input
              type="radio"
              name={name}
              value={o.value}
              checked={props.value === o.value}
              disabled={o.disabled}
              onChange={() => props.onChange(o.value)}
              data-kit="choice-tile-input"
            />
            <span data-kit="choice-tile-label" data-text="control">
              {o.label}
            </span>
            <Show when={o.hint}>{(h) => <span data-kit="choice-tile-hint">{h()}</span>}</Show>
          </label>
        )}
      </For>
    </fieldset>
  );
}
