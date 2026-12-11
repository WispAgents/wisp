// Edit project (v1 projects.js editProject, #663): a right-click on a project opens it. Its name (selected, to type
// over), its colour as a row of swatches, the folder under them, then Cancel and Save. A blank name can't be saved;
// Enter saves, Escape (the dialog's) leaves it as it was. The caller owns the values and the write.
import { For, onMount, type JSX } from 'solid-js';
import { Button } from '../controls/Button.tsx';
import { Input } from '../controls/Input.tsx';
import { ProjectBadge } from '../shell-list/ProjectBadge.tsx';
import '../css/app-projects.css';

export interface ProjectEditProps {
  readonly name: string;
  readonly onName: (name: string) => void;
  readonly color: string;
  readonly colours: readonly { readonly value: string; readonly label: string }[];
  readonly onColour: (colour: string) => void;
  /** the folder (`~/code/api`), under the fields */
  readonly where: string;
  readonly nameLabel: string;
  readonly colourLabel: string;
  readonly cancelLabel: string;
  readonly saveLabel: string;
  readonly onCancel: () => void;
  readonly onSave: () => void;
}

export function ProjectEdit(props: ProjectEditProps): JSX.Element {
  let field: HTMLInputElement | undefined;
  onMount(() =>
    requestAnimationFrame(() => {
      field?.focus();
      field?.select();
    }),
  );
  const blank = (): boolean => !props.name.trim();
  return (
    <form
      data-kit="pe-form"
      data-part="project.edit"
      onSubmit={(e) => {
        e.preventDefault();
        if (!blank()) props.onSave();
      }}
    >
      <label data-kit="pe-field">
        <span>{props.nameLabel}</span>
        <Input
          ref={(el) => (field = el)}
          part="project.edit.name"
          value={props.name}
          spellcheck={false}
          autocomplete="off"
          maxLength={80}
          onInput={(v) => props.onName(v)}
        />
      </label>
      <div data-kit="pe-field">
        <span id="pe-colour">{props.colourLabel}</span>
        <div data-kit="pe-colours" data-layout="wrap" data-part="project.edit.colours" role="radiogroup" aria-labelledby="pe-colour">
          <For each={props.colours}>
            {(c) => (
              <button
                type="button"
                data-kit="pj-swatch"
                data-color={c.value}
                role="radio"
                aria-checked={c.value === props.color}
                aria-label={c.label}
                title={c.label}
                onClick={() => props.onColour(c.value)}
              >
                <ProjectBadge name={props.name} size="lg" decorative />
              </button>
            )}
          </For>
        </div>
      </div>
      <p data-kit="pe-where" data-part="project.edit.where">
        {props.where}
      </p>
      <div data-kit="pe-foot">
        <Button variant="ghost" onClick={() => props.onCancel()} part="project.edit.cancel">
          {props.cancelLabel}
        </Button>
        <Button variant="primary" type="submit" disabled={blank()} part="project.edit.save">
          {props.saveLabel}
        </Button>
      </div>
    </form>
  );
}
