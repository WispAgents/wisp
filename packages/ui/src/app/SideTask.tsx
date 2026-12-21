// Another task's page in the side panel (/side, a side discussion beside its main task): the column the main pane gives
// a task (the head over the body and the reply box) and the `pane` container its parts size by (app-task.css).
import type { JSX } from 'solid-js';

export function SideTask(props: { readonly children?: JSX.Element }): JSX.Element {
  return (
    <section data-kit="side-task" data-part="side.task">
      {props.children}
    </section>
  );
}
