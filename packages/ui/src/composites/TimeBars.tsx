// A run's steps on one time axis (ADR-0204, the workflow board's Debug → Timeline): a row per step, its name, a lane
// where it waited (needs ended → it started: a slot, an approval, a limit) then worked, and how long. The steps that set
// the run's length (its critical path) are drawn in the accent, the others quieter, a step that never ran hatched.
// Its own file and CSS, so it ships with the board's lazy chunk and not the first screen (ADR-0011).
import { For, Show, type JSX } from 'solid-js';
import { sub, type KitProps, type PartName } from '../core/props.ts';
import '../css/time-bars.css';

export interface TimeBar {
  readonly key: string;
  readonly label: string;
  /** 0–1 of the run: where its wait starts (when it was ready) */
  readonly at: number;
  /** 0–1 of the run: how long it waited, then how long it worked */
  readonly wait: number;
  readonly work: number;
  /** on the critical path */
  readonly critical?: boolean;
  /** never ran (skipped, failed before it started): a hatched mark where that was decided */
  readonly never?: boolean;
  /** on the right: `61.3s`, `—` */
  readonly value: string;
  /** what hovering it says: `waited 519.9s · worked 61.3s · $0.00` */
  readonly tip: string;
}

export interface TimeBarsProps extends KitProps {
  readonly bars: readonly TimeBar[];
  readonly label: string;
  /** the legend's three words: waiting, working, critical path */
  readonly legend: readonly [string, string, string];
}

export function TimeBars(props: TimeBarsProps): JSX.Element {
  const part = (): PartName => props.part ?? 'ui.time-bars';
  const pct = (x: number): string => `${Math.min(100, Math.max(0, x * 100))}%`;
  return (
    <div id={props.id} data-kit="time-bars" data-part={part()} role="img" aria-label={props.label}>
      <For each={props.bars}>
        {(b) => (
          <div data-kit="time-bar" data-part={sub(part(), 'row')} title={b.tip} data-critical={b.critical ? '' : undefined}>
            <span data-kit="time-bar-name">{b.label}</span>
            <span data-kit="time-bar-lane">
              <Show when={!b.never} fallback={<i data-kit="time-bar-never" style={{ '--k-at': pct(b.at) }} />}>
                <Show when={b.wait > 0}>
                  <i data-kit="time-bar-wait" style={{ '--k-at': pct(b.at), '--k-w': pct(b.wait) }} />
                </Show>
                <i data-kit="time-bar-work" style={{ '--k-at': pct(b.at + b.wait), '--k-w': pct(b.work) }} />
              </Show>
            </span>
            <span data-kit="time-bar-value">{b.value}</span>
          </div>
        )}
      </For>
      <div data-kit="time-bars-legend" data-layout="wrap" data-part={sub(part(), 'legend')}>
        <span data-k="wait">{props.legend[0]}</span>
        <span data-k="work">{props.legend[1]}</span>
        <span data-k="critical">{props.legend[2]}</span>
      </div>
    </div>
  );
}
