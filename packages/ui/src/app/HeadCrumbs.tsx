// The task head's crumbs before its title (TaskHead): a subtask's lineage (Root › Lead ›) or the task a page belongs
// to (a workflow's board), each a button that opens it. Its own file and CSS, loaded lazily by TaskHead.
import '../css/crumbs.css';
import type { JSX } from 'solid-js';
import { ForKeyed } from '../core/keyed.tsx';
import { Icon } from '../content/Icon.tsx';

/** A crumb before the title: what it opens, its words and its tooltip. */
export interface HeadCrumb {
  readonly label: string;
  readonly title?: string;
  readonly part?: string;
  /** keys the crumb in a trail (a task's key); the label otherwise */
  readonly id?: string;
  readonly onClick: () => void;
}

export function HeadCrumbs(props: { readonly crumbs: readonly HeadCrumb[]; readonly label?: string | undefined }): JSX.Element {
  return (
    <nav data-kit="sh-crumbs" data-part="split.crumbs" data-depth={props.crumbs.length} aria-label={props.label}>
      <ForKeyed each={props.crumbs} by={(c) => c.id ?? c.label}>
        {(c) => (
          <>
            <button type="button" data-kit="sh-crumb" data-part={c().part ?? 'split.crumb'} title={c().title ?? c().label} onClick={() => c().onClick()}>
              {c().label}
            </button>
            <span data-kit="sh-crumb-sep" aria-hidden="true">
              <Icon name="chevron" size="sm" />
            </span>
          </>
        )}
      </ForKeyed>
    </nav>
  );
}
