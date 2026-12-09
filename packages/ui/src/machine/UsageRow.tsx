// UsageRow: a row of a resource table (This Mac's What's using it, Left behind, Free up space): who,
// with a line under it, then numbers in fixed-width tabular columns (RAM, CPU, Folder), then the
// row's actions. The columns never move when a number grows or a row is stopped (design/layout.md
// §4). In a narrow box the numbers drop to a second line, each with its label, by container query.
// `UsageHead` labels the columns once, above the rows.
import { For, Show, type JSX } from 'solid-js';
import { sub, flag, type KitProps, type PartName } from '../core/props.ts';
import { Skeleton } from '../content/Skeleton.tsx';
import { Icon } from '../content/Icon.tsx';
import { Spinner } from '../controls/Spinner.tsx';
import '../css/machine.css';

export interface UsageCell {
  /** the column's name: shown in the head, and beside the number when stacked */
  readonly label: string;
  readonly value: string;
}

export interface UsageRowProps extends KitProps {
  readonly title: string;
  /** opens what the row is (a task): the title becomes a button */
  readonly onOpen?: () => void;
  readonly sub?: string;
  /** the title's tooltip when the title is a short form ("python3 qa/parity.mjs" of a whole command line); default
   * the title. Additive (2026-11-27). */
  readonly tip?: string;
  readonly mono?: boolean;
  readonly cells: readonly UsageCell[];
  readonly actions?: JSX.Element;
  /** acted on and waiting for the peer: dimmed, actions stay where they are */
  readonly busy?: boolean;
  /** at work on what the row is (Free up space removing its folders): a spinner before the title, this its label.
   * The row isn't dimmed: what's under it says how far it got. Additive (2026-12-09). */
  readonly working?: string;
  /** under the title and its line: the row's parts (`UsageSteps`). Additive (2026-12-09). */
  readonly children?: JSX.Element;
  /** its parts are listed under it (`children`): the numbers and actions stay on the title's line */
  readonly open?: boolean;
}

export function UsageRow(props: UsageRowProps): JSX.Element {
  const part = (): PartName => props.part ?? 'ui.usage-row';
  const title = (): JSX.Element => (
    <span data-kit="usage-title" data-text="control" data-mono={flag(props.mono)} title={props.tip ?? props.title}>
      {props.title}
    </span>
  );
  return (
    <div id={props.id} data-kit="usage-row" data-part={part()} data-cols={props.cells.length} data-busy={flag(props.busy)} data-open={flag(props.open)}>
      <div data-kit="usage-who">
        <Show
          when={props.working}
          fallback={
            <Show when={props.onOpen} fallback={title()}>
              {(open) => (
                <button type="button" data-kit="usage-open" onClick={() => open()()}>
                  {title()}
                </button>
              )}
            </Show>
          }
        >
          {(label) => (
            <span data-kit="usage-working">
              <Spinner label={label()} in="usage" />
              {title()}
            </span>
          )}
        </Show>
        <Show when={props.sub}>
          <small data-kit="usage-sub" data-text="control" title={props.sub}>
            {props.sub}
          </small>
        </Show>
        {props.children}
      </div>
      <For each={props.cells}>
        {(c) => (
          <span data-kit="usage-cell" data-label={c.label}>
            {c.value}
          </span>
        )}
      </For>
      <div data-kit="usage-actions" data-part={sub(part(), 'actions')}>
        {props.actions}
      </div>
    </div>
  );
}

/** One part of a row being worked through: `done` went, `now` is going, `wait` is next, `kept` stayed. */
export type UsageStepState = 'done' | 'now' | 'wait' | 'kept';

export interface UsageStep {
  readonly key: string;
  readonly label: string;
  readonly state: UsageStepState;
}

export interface UsageStepsProps extends KitProps {
  readonly steps: readonly UsageStep[];
  /** the label of each state, read aloud and in the tooltip ("Removed", "Removing", "Waiting", "Stayed") */
  readonly states: Readonly<Record<UsageStepState, string>>;
  /** a last line for the parts not listed ("+ 3 more") */
  readonly more?: string;
}

/** A row's parts as they're worked through, one line each (Free up space's folders as they go): a tick and struck
 * through once done, a spinner on the one going now, the rest waiting. Keyed: a line changes state in place. */
export function UsageSteps(props: UsageStepsProps): JSX.Element {
  return (
    <ul data-kit="usage-steps" data-part={props.part ?? 'ui.usage-steps'}>
      <For each={props.steps}>
        {(s) => (
          <li data-kit="usage-step" data-state={s.state} data-text="control" title={`${props.states[s.state]}: ${s.label}`}>
            <span data-kit="usage-step-mark">
              <Show when={s.state === 'now'} fallback={<Show when={s.state === 'done'}>{<Icon name="check" size="sm" label={props.states.done} />}</Show>}>
                <Spinner label={props.states.now} in="usage" />
              </Show>
            </span>
            <span data-kit="usage-step-label">{s.label}</span>
          </li>
        )}
      </For>
      <Show when={props.more}>
        <li data-kit="usage-step" data-state="wait" data-text="control">
          <span data-kit="usage-step-mark" />
          <span data-kit="usage-step-label">{props.more}</span>
        </li>
      </Show>
    </ul>
  );
}

export interface UsageHeadProps extends KitProps {
  readonly labels: readonly string[];
}

/** The column labels, aligned over the cells of the rows below. */
export function UsageHead(props: UsageHeadProps): JSX.Element {
  return (
    <div id={props.id} data-kit="usage-row" data-head="" data-part={props.part ?? 'ui.usage-head'} data-cols={props.labels.length} aria-hidden="true">
      <div data-kit="usage-who" />
      <For each={props.labels}>{(l) => <span data-kit="usage-cell">{l}</span>}</For>
      <div data-kit="usage-actions" />
    </div>
  );
}

/** A placeholder row of the real shape while nothing has been read yet. */
export function UsageSkeleton(props: { readonly cols: number; readonly part?: PartName }): JSX.Element {
  return (
    <div data-kit="usage-row" data-part={props.part ?? 'ui.usage-row'} data-cols={props.cols} aria-hidden="true">
      <div data-kit="usage-who">
        <Skeleton width="2/3" />
        <Skeleton width="1/3" />
      </div>
      <For each={Array.from({ length: props.cols })}>
        {() => (
          <span data-kit="usage-cell">
            <Skeleton width="full" />
          </span>
        )}
      </For>
      <div data-kit="usage-actions">
        <Skeleton shape="pill" width="control-lg" />
      </div>
    </div>
  );
}

/** The box rows sit in: its width (not the window's) decides when the numbers stack. */
export function UsageList(props: KitProps & { readonly children?: JSX.Element }): JSX.Element {
  return (
    <div id={props.id} data-kit="usage-list" data-part={props.part ?? 'ui.usage-list'}>
      {props.children}
    </div>
  );
}
