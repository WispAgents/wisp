// A run of check-ins the agent scheduled for itself (resume_later), drawn in the place of their prompts: one strip
// titled with what they are, a dot per check-in and a row each (its time, the agent's own words, what came of it). The
// owner's pick C (design/mockups/scheduled-checkins.html). Its CSS loads with it, off the first screen.
import { For, Show, createSignal, onCleanup, type JSX } from 'solid-js';
import { flag } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import '../css/check-in-run.css';

/** One check-in: `done` ran, `now` is running, `failed` stopped or erred, `next` is scheduled and not sent yet. */
export interface CheckInRow {
  readonly id: string;
  readonly time: string;
  /** the tooltip on its time: set when, for when, late why */
  readonly timeTitle?: string | undefined;
  readonly text: string;
  readonly result?: string | undefined;
  readonly tone: 'done' | 'now' | 'failed' | 'next';
  /** it ran late (wisp was off when it was due): its result reads in the warning colour */
  readonly late?: boolean | undefined;
  /** its answer shown: under its row, in the box */
  readonly open?: boolean | undefined;
  /** the open row's place for its answer, under its line: the page mounts the turn there (undefined when it goes) */
  readonly slot?: ((el: HTMLElement | undefined) => void) | undefined;
  /** show or hide its answer; none: the row isn't a button (the next one, the one whose answer always shows) */
  readonly onToggle?: (() => void) | undefined;
}

export interface CheckInRunProps {
  readonly title: string;
  readonly meta: string;
  readonly rows: readonly CheckInRow[];
  /** the rows folded away label and the unfold label, for the head's button */
  readonly foldLabel: string;
  readonly unfoldLabel: string;
}

export function CheckInRun(p: CheckInRunProps): JSX.Element {
  const [folded, setFolded] = createSignal(false);
  return (
    <section data-kit="checkins" data-part="turn.checkins" data-folded={flag(folded())}>
      <button type="button" data-kit="checkins-head" aria-expanded={!folded()} title={folded() ? p.unfoldLabel : p.foldLabel} onClick={() => setFolded((f) => !f)}>
        <Icon name="clock" />
        <b data-kit="checkins-title">{p.title}</b>
        <span data-kit="checkins-meta">{p.meta}</span>
        <span data-kit="checkins-chev">
          <Icon name="chevron" />
        </span>
      </button>
      <div data-kit="checkins-track" aria-hidden="true">
        <For each={p.rows}>{(r, i) => (
          <>
            <Show when={i() > 0}>
              <span data-kit="checkins-wire" />
            </Show>
            <span data-kit="checkins-dot" data-tone={r.tone} data-late={flag(r.late)} />
          </>
        )}</For>
      </div>
      <Show when={!folded()}>
        <ol data-kit="checkins-rows">
          <For each={p.rows}>
            {(r) => {
              const body = (
                <>
                  <time data-kit="checkins-time" title={r.timeTitle}>{r.time}</time>
                  <span data-kit="checkins-text">{r.text}</span>
                  <Show when={r.result}>{(x) => <span data-kit="checkins-result" data-late={flag(r.late)}>{x()}</span>}</Show>
                </>
              );
              return (
                <li data-kit="checkins-row" data-tone={r.tone}>
                  <Show when={r.onToggle} fallback={<div data-kit="checkins-line">{body}</div>}>
                    {(toggle) => (
                      <button type="button" data-kit="checkins-line" aria-expanded={!!r.open} onClick={() => toggle()()}>
                        {body}
                      </button>
                    )}
                  </Show>
                  <Show when={r.open && r.slot}>{(slot) => <RowMore slot={slot()} />}</Show>
                </li>
              );
            }}
          </For>
        </ol>
      </Show>
    </section>
  );
}

/** An open row's answer, inside the box under its line: an empty place the page fills with that turn (a Portal). */
function RowMore(p: { readonly slot: (el: HTMLElement | undefined) => void }): JSX.Element {
  onCleanup(() => p.slot(undefined));
  return <div data-kit="checkins-more" ref={(el) => p.slot(el)} />;
}
