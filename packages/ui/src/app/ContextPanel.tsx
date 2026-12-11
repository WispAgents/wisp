// What went into a task's first request (ADR-0208, design/mockups/context-debug.html option A): the total in big
// figures with what it is out of, one bar of its parts by category with their legend, then the lists that fold open
// (instruction files, MCP servers with their state, skills, agents, tools), a note, and a foot line. Value for value:
// the owner counts and words everything; the panel only lays it out. Loaded with the dialog that shows it.
import { For, Show, type JSX } from 'solid-js';
import { sub, type KitProps, type PartName } from '../core/props.ts';
import '../css/context-panel.css';

/** A part of the request: its category id (the bar's colour), its name and its size in words ("3.5k"). */
export interface ContextPart {
  readonly id: string;
  readonly label: string;
  readonly tokens: number;
  readonly text: string;
}

export interface ContextRow {
  readonly name: string;
  /** the full name, when `name` is cut (a path) */
  readonly title?: string;
  /** a small word after it: `project`, `connected`, `needs sign-in` */
  readonly tag?: string;
  /** the tag is a problem (a server that didn't connect) */
  readonly warn?: boolean;
  /** its size or count, on the right */
  readonly value?: string;
}

export interface ContextSection {
  readonly id: string;
  readonly title: string;
  /** on the right of its head: "3 files · 8.8k" */
  readonly count: string;
  readonly rows: readonly ContextRow[];
  /** shown open (the instruction files, a server that didn't connect) */
  readonly open?: boolean;
}

export interface ContextPanelProps extends KitProps {
  /** "25.9k", and what it is ("input tokens of 400k (6%)"); none while it isn't known */
  readonly total?: { readonly figure: string; readonly label: string } | undefined;
  readonly parts: readonly ContextPart[];
  readonly sections: readonly ContextSection[];
  /** a line under the lists (what stays out of the request) */
  readonly note?: string | undefined;
  /** the foot's words (the CLI's version, the mode) */
  readonly foot?: string | undefined;
  /** the foot's controls (Copy as text) */
  readonly actions?: JSX.Element;
  /** shown when nothing is known yet */
  readonly empty?: string;
}

export function ContextPanel(props: ContextPanelProps): JSX.Element {
  const part = (): PartName => props.part ?? 'ui.context';
  const sum = (): number => props.parts.reduce((n, p) => n + p.tokens, 0);
  return (
    <div data-kit="ctx" data-part={part()}>
      <div data-kit="ctx-body">
        <Show when={props.total}>
          {(t) => (
            <div data-kit="ctx-total">
              <b>{t().figure}</b>
              <span>{t().label}</span>
            </div>
          )}
        </Show>
        <Show when={sum() > 0}>
          <div data-kit="ctx-bar" role="img" aria-label={props.parts.map((p) => `${p.label} ${p.text}`).join(', ')}>
            <For each={props.parts}>{(p) => <i data-c={p.id} style={{ '--w': `${(p.tokens / sum()) * 100}%` }} />}</For>
          </div>
          <div data-kit="ctx-legend" data-layout="wrap">
            <For each={props.parts}>
              {(p) => (
                <span>
                  <i data-c={p.id} />
                  {p.label} {p.text}
                </span>
              )}
            </For>
          </div>
        </Show>
        <For each={props.sections}>
          {(s) => (
            <details data-kit="ctx-sec" data-part={sub(part(), 'section')} data-id={s.id} open={s.open}>
              <summary>
                <b>{s.title}</b>
                <span>{s.count}</span>
              </summary>
              <ul>
                <For each={s.rows}>
                  {(r) => (
                    <li>
                      <span data-kit="ctx-name" title={r.title ?? r.name}>
                        {r.name}
                      </span>
                      <Show when={r.tag}>
                        <span data-kit="ctx-tag" data-warn={r.warn ? '' : undefined}>
                          {r.tag}
                        </span>
                      </Show>
                      <Show when={r.value}>
                        <span data-kit="ctx-val">{r.value}</span>
                      </Show>
                    </li>
                  )}
                </For>
              </ul>
            </details>
          )}
        </For>
        <Show when={props.note}>
          <p data-kit="ctx-note">{props.note}</p>
        </Show>
        <Show when={!props.total && props.parts.length === 0 && props.sections.length === 0 && props.empty}>
          <p data-kit="ctx-note">{props.empty}</p>
        </Show>
      </div>
      <Show when={props.foot || props.actions}>
        <div data-kit="ctx-foot">
          <span>{props.foot}</span>
          {props.actions}
        </div>
      </Show>
    </div>
  );
}
