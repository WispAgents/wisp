// PromptCard: a saved prompt edited in New task's own box (owner, 2026-12-04: the New recipe dialog "B · like the
// composer", design/mockups/recipe-new.html). The launcher's frame: what it runs in on top ("in [project ▾]"), the text,
// and a bar of chips under it (the mode, the harness). Unlike PromptBox it sends nothing: ⌘↵ / Ctrl+↵ is the form's
// own OK (`onSubmit`). A recipe's `{field}`s are marked in place: a mirror of the text sits under the transparent
// textarea, drawing each field as a token, so the caret and selection stay the browser's own.
import { children, createEffect, For, on, onMount, Show, type JSX } from 'solid-js';
import { fitTextarea } from '../core/autosize.ts';
import { sub, type KitProps, type PartName } from '../core/props.ts';
import '../css/prompt-card.css';

export interface PromptCardProps extends KitProps {
  readonly 'aria-label': string;
  /** The text, controlled. Absent: the body shows `children` instead (a trigger that runs a saved recipe). */
  readonly value?: string;
  readonly onInput?: (value: string) => void;
  readonly placeholder?: string;
  /** Over the text: "in [project ▾]". */
  readonly top?: JSX.Element;
  /** Under the text: the mode and harness chips. One line; it never wraps on a desktop width. */
  readonly bar?: JSX.Element;
  /** Draw `{name}` as a field token (recipes). */
  readonly fields?: boolean;
  /** ⌘↵ / Ctrl+↵ in the text. */
  readonly onSubmit?: () => void;
  readonly minRows?: number;
  readonly maxRows?: number;
  readonly autofocus?: boolean;
  readonly children?: JSX.Element;
}

/** The text cut into plain runs and `{field}` tokens, for the mirror. The same rule as a recipe's fields. */
export function fieldRuns(text: string): { readonly text: string; readonly field: boolean }[] {
  const out: { text: string; field: boolean }[] = [];
  let at = 0;
  for (const m of text.matchAll(/\{[A-Za-z_][\w-]*\}/g)) {
    const i = m.index;
    if (i > at) out.push({ text: text.slice(at, i), field: false });
    out.push({ text: m[0], field: true });
    at = i + m[0].length;
  }
  if (at < text.length) out.push({ text: text.slice(at), field: false });
  return out;
}

export function PromptCard(props: PromptCardProps): JSX.Element {
  const part = (): PartName => props.part ?? 'ui.promptCard';
  // each slot resolved once: reading a JSX prop twice (a Show's `when`, then its body) makes its components twice
  const top = children(() => props.top);
  const bar = children(() => props.bar);
  const note = children(() => props.children);
  let box: HTMLTextAreaElement | undefined;
  let mirror: HTMLDivElement | undefined;
  const fit = (): void => {
    if (box) fitTextarea(box, props.minRows ?? 4, props.maxRows ?? 12);
  };
  onMount(() => {
    fit();
    if (props.autofocus) box?.focus({ preventScroll: true });
  });
  createEffect(on(() => props.value, () => queueMicrotask(fit), { defer: true }));
  return (
    <div data-kit="prompt-card" data-part={part()} id={props.id}>
      <Show when={top()}>
        <div data-kit="prc-top" data-part={sub(part(), 'top')}>
          {top()}
        </div>
      </Show>
      <Show when={props.value !== undefined} fallback={<div data-kit="prc-note">{note()}</div>}>
        <div data-kit="prc-text">
          <Show when={props.fields}>
            {/* a trailing space keeps a last empty line's height, as the textarea draws it */}
            <div data-kit="prc-mirror" aria-hidden="true" ref={mirror}>
              <For each={fieldRuns(props.value ?? '')}>{(r) => (r.field ? <mark data-kit="prc-field">{r.text}</mark> : r.text)}</For>{' '}
            </div>
          </Show>
          <textarea
            ref={box}
            data-kit="prc-input"
            data-part={sub(part(), 'input')}
            data-fields={props.fields ? '' : undefined}
            rows={props.minRows ?? 4}
            spellcheck={false}
            value={props.value ?? ''}
            placeholder={props.placeholder}
            aria-label={props['aria-label']}
            onInput={(e) => {
              props.onInput?.(e.currentTarget.value);
              fit();
            }}
            onScroll={(e) => {
              if (mirror) mirror.scrollTop = e.currentTarget.scrollTop;
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && props.onSubmit) {
                e.preventDefault();
                props.onSubmit();
              }
            }}
          />
        </div>
      </Show>
      <Show when={bar()}>
        <div data-kit="prc-bar" data-part={sub(part(), 'bar')}>
          {bar()}
        </div>
      </Show>
    </div>
  );
}
