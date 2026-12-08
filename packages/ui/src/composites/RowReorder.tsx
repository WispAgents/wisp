// Hover-only reorder controls for a feed row (Move to top, Move up, Move down): hidden at rest, revealed only on hover
// and keyboard focus-within, and hidden on touch screens. Loaded lazily after the first screen (ADR-0185).
import { Show, type JSX } from 'solid-js';
import '../css/row-reorder.css';
import { sub, type PartName } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import type { IconName } from '../content/icons.ts';

export function RowReorder(props: {
  readonly grip?: boolean | undefined;
  readonly gripLabel?: string | undefined;
  readonly onTop?: (() => void) | undefined;
  readonly onReset?: (() => void) | undefined;
  readonly onUp?: (() => void) | undefined;
  readonly onDown?: (() => void) | undefined;
  readonly topLabel?: string | undefined;
  readonly resetLabel?: string | undefined;
  readonly upLabel?: string | undefined;
  readonly downLabel?: string | undefined;
  readonly part?: PartName;
}): JSX.Element {
  const part = (): PartName => props.part ?? 'ui.row-reorder';
  const any = (): boolean => props.onTop !== undefined || props.onReset !== undefined || props.onUp !== undefined || props.onDown !== undefined;
  const btn = (icon: IconName, label: string, subPart: string, run: () => void): JSX.Element => (
    <button
      type="button"
      tabIndex={-1}
      aria-hidden="true"
      aria-label={label}
      title={label}
      data-kit="row-reorder-btn"
      data-part={sub(part(), subPart)}
      onClick={(e) => {
        e.stopPropagation();
        run();
      }}
    >
      <Icon name={icon} size="xs" />
    </button>
  );
  return (
    <>
      <Show when={props.grip}>
        <span aria-hidden="true" title={props.gripLabel} data-kit="row-reorder-grip" data-part={sub(part(), 'grip')}>
          <Icon name="grip" size="xs" />
        </span>
      </Show>
      <Show when={any()}>
        <div data-kit="row-reorder" data-part={part()}>
          <Show when={props.onTop}>{(fn) => btn('to-top', props.topLabel ?? '', 'top', fn())}</Show>
          <Show when={props.onReset}>{(fn) => btn('undo', props.resetLabel ?? '', 'reset', fn())}</Show>
          <Show when={props.onUp}>{(fn) => btn('arrow-up', props.upLabel ?? '', 'up', fn())}</Show>
          <Show when={props.onDown}>{(fn) => btn('arrow-down', props.downLabel ?? '', 'down', fn())}</Show>
        </div>
      </Show>
    </>
  );
}
