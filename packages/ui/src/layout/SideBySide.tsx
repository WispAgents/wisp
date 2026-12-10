// SideBySide: a page and a pane beside it at the task side panel's width (--size-side), with a line between; no grip.
// For a pane a page opens over itself (the workflow board's Debug panel, ADR-0204). Not Split: Split is Zag's splitter,
// and one more lazy user of it split Zag's shared helpers into chunks whose names the first screen's preload list
// carries (the phone's first screen went over its budget, ADR-0011). Its own CSS, so it loads with the page using it.
import type { JSX } from 'solid-js';
import { sub, type KitProps, type PartName } from '../core/props.ts';
import '../css/side-by-side.css';

export interface SideBySideProps extends KitProps {
  readonly main: JSX.Element;
  readonly side: JSX.Element;
  /** the pane's accessible name (a `complementary` landmark) */
  readonly sideLabel: string;
}

export function SideBySide(props: SideBySideProps): JSX.Element {
  const part = (): PartName => props.part ?? 'ui.side-by-side';
  return (
    <div id={props.id} data-kit="side-by-side" data-part={part()}>
      <div data-kit="side-by-side-main" data-part={sub(part(), 'main')}>
        {props.main}
      </div>
      <aside data-kit="side-by-side-side" data-part={sub(part(), 'side')} aria-label={props.sideLabel}>
        {props.side}
      </aside>
    </div>
  );
}
