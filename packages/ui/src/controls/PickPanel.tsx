// PickPanel and PickColumns (ADR-0190, mock B's answer dialog): a bare dialog's whole surface. The head is one line,
// a name on the left and its tools on the right (Type it | 1Password), over a line; the body; a foot bar under a line
// (the picked reference and Provide). PickColumns is a finder: each column a titled list (vaults, items, fields), a
// line between columns, rows edge to edge, the picked one lit, a chevron where picking goes one level deeper. Its CSS
// loads with it (css/pick-panel.css), so the first screen doesn't carry it.
import { Index, Show, type JSX } from "solid-js";
import { flag, sub, type KitProps, type PartName } from "../core/props.ts";
import { Icon } from "../content/Icon.tsx";
import "../css/pick-panel.css";

export interface PickPanelProps extends KitProps {
  /** the name in the head (a secret's NAME, in mono) */
  readonly title: string;
  /** at the head's right: a segmented switch, a close */
  readonly tools?: JSX.Element;
  /** the body edge to edge (PickColumns), no padding */
  readonly flush?: boolean;
  /** the bar under the body */
  readonly foot?: JSX.Element;
  readonly children?: JSX.Element;
}

export function PickPanel(props: PickPanelProps): JSX.Element {
  const part = (): PartName => props.part ?? "ui.pick-panel";
  return (
    <div data-kit="pick-panel" data-part={part()}>
      <header data-kit="pick-panel-head" data-part={sub(part(), "head")}>
        <h2 data-kit="pick-panel-title">{props.title}</h2>
        {props.tools}
      </header>
      <div data-kit="pick-panel-body" data-flush={flag(props.flush === true)}>
        {props.children}
      </div>
      <Show when={props.foot}>
        <footer data-kit="pick-panel-foot" data-part={sub(part(), "foot")}>
          {props.foot}
        </footer>
      </Show>
    </div>
  );
}

export interface PickItem {
  readonly value: string;
  readonly label: string;
  /** on hover: what it stands for (a field's reference) */
  readonly hint?: string;
  /** picking it opens a list of its own (a chevron at the end) */
  readonly more?: boolean;
}

export interface PickColumn {
  readonly title: string;
  /** undefined while it loads */
  readonly items: readonly PickItem[] | undefined;
  readonly picked?: string | undefined;
  readonly onPick: (value: string) => void;
  /** said when it's loaded and empty; nothing to say: blank */
  readonly empty?: string;
}

export interface PickColumnsProps extends KitProps {
  /** what the lists are, read out */
  readonly label: string;
  readonly columns: readonly PickColumn[];
}

export function PickColumns(props: PickColumnsProps): JSX.Element {
  const part = (): PartName => props.part ?? "ui.pick-columns";
  return (
    <div
      data-kit="pick-columns"
      data-part={part()}
      role="group"
      aria-label={props.label}
      style={{ "--cols": String(props.columns.length) }}
    >
      {/* by position: a pick rebuilds the lists, and rows and columns stay (focus, scroll) */}
      <Index each={props.columns}>
        {(col) => {
          const c = (): PickColumn => col();
          return (
            <div
              data-kit="pick-column"
              role="listbox"
              aria-label={c().title}
              data-part={sub(part(), "column")}
            >
              <div data-kit="pick-column-title" aria-hidden="true">
                {c().title}
              </div>
              <Show
                when={c().items}
                fallback={<div data-kit="pick-column-empty">…</div>}
              >
                {(items) => (
                  <Show
                    when={items().length > 0}
                    fallback={
                      <Show when={c().empty}>
                        {(e) => <div data-kit="pick-column-empty">{e()}</div>}
                      </Show>
                    }
                  >
                    <Index each={items()}>
                      {(x) => (
                        <button
                          type="button"
                          role="option"
                          data-kit="pick-item"
                          data-part={sub(part(), "row")}
                          aria-selected={c().picked === x().value}
                          title={x().hint ?? x().label}
                          onClick={() => c().onPick(x().value)}
                        >
                          <span>{x().label}</span>
                          <Show when={x().more}>
                            <Icon name="chevron" size="sm" />
                          </Show>
                        </button>
                      )}
                    </Index>
                  </Show>
                )}
              </Show>
            </div>
          );
        }}
      </Index>
    </div>
  );
}
