// Float: a box placed at a point of the window, over everything (wisp for Chrome's composer beside what was picked on
// the page, its corner card; ADR-0186). The caller works out where (pure geometry) and hands in the numbers; the box
// keeps them as private custom properties. Its rule is in `@wisp/ui/styles/float` (import it where Float is used: never
// on the shell's first screen).
import type { JSX } from 'solid-js';
import type { KitProps, WithChildren } from '../core/props.ts';

export interface FloatProps extends KitProps, WithChildren {
  /** its top-left corner, in px from the window's */
  readonly x: number;
  readonly y: number;
  /** its width in px; unset: as wide as its content */
  readonly width?: number | undefined;
  readonly ref?: (el: HTMLDivElement) => void;
}

export function Float(props: FloatProps): JSX.Element {
  return (
    <div
      ref={(el) => props.ref?.(el)}
      id={props.id}
      data-kit="float"
      data-part={props.part ?? 'ui.float'}
      style={{ '--k-x': `${Math.round(props.x)}px`, '--k-y': `${Math.round(props.y)}px`, ...(props.width !== undefined && { '--k-w': `${Math.round(props.width)}px` }) }}
    >
      {props.children}
    </div>
  );
}
