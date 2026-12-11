// ProjectBadge: a project as two letters on a soft square in its colour, wherever wisp used to draw its dot (owner
// 2026-12-11: "instead of dots we use the first 2 chars of project"): task rows, the project picker and chips, ⌘K,
// the Projects sheet, a task's head. The project's name is its tooltip unless `decorative` (a name already beside it).
import type { JSX } from 'solid-js';
import type { ProjectColor } from '@wisp/tokens';
import type { KitProps } from '../core/props.ts';
import { badgeLetters } from './badge-letters.ts';

export interface ProjectBadgeProps extends KitProps {
  /** the project's name: the two letters come from it */
  readonly name: string;
  /** its colour; unset, the colour of the element it sits in (`data-color` sets `--pc`) */
  readonly color?: ProjectColor | undefined;
  /** xs 14 (beside a name in a chip or menu), sm 16, md 18 (a task row, the default), lg 22 */
  readonly size?: 'xs' | 'sm' | 'md' | 'lg';
  /** its name is written right beside it: no name of its own for screen readers */
  readonly decorative?: boolean;
  /** the other projects the task also works in: up to two show as squares stacked behind it, all are in its name */
  readonly also?: readonly { readonly name: string; readonly color?: ProjectColor | undefined }[] | undefined;
}

/** The badge's name: its project, then those it also works in ("wisp, api"). */
const labelOf = (props: ProjectBadgeProps): string => [props.name, ...(props.also ?? []).map((a) => a.name)].join(', ');

export function ProjectBadge(props: ProjectBadgeProps): JSX.Element {
  return (
    <span
      id={props.id}
      data-kit="project-badge"
      data-part={props.part ?? 'ui.project-badge'}
      data-size={props.size ?? 'md'}
      role={props.decorative ? undefined : 'img'}
      aria-label={props.decorative ? undefined : labelOf(props)}
      aria-hidden={props.decorative ? 'true' : undefined}
      title={props.decorative ? undefined : labelOf(props)}
      data-stack={props.also?.length ? Math.min(props.also.length, 2) : undefined}
      style={{
        ...(props.color && { '--k-pb': `var(--${props.color})` }),
        ...(props.also?.[0]?.color && { '--k-pb2': `var(--${props.also[0].color})` }),
        ...(props.also?.[1]?.color && { '--k-pb3': `var(--${props.also[1].color})` }),
      }}
    >
      {badgeLetters(props.name)}
    </span>
  );
}
