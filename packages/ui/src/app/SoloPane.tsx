// One pane alone, filling its window (ADR-0182): a side pane popped out into a window of its own (Design mode's
// preview undocked). Its own file and sheet, so only a window that is one loads them.
import type { JSX } from 'solid-js';
import '../css/solo-pane.css';

export function SoloPane(props: { readonly children: JSX.Element; readonly label: string }): JSX.Element {
  return (
    <main data-kit="solo-pane" data-part="solo" aria-label={props.label}>
      {props.children}
    </main>
  );
}
