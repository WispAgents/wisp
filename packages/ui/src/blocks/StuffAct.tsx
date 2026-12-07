// One action under a `stuff` block, from a plugin (`shell.block:stuff`, ADR-0182: Design mode's Edit in Design mode):
// a quiet button on its own line. Its own file and sheet, so they load with the plugin part that uses them.
import type { JSX } from 'solid-js';
import { Button } from '../controls/Button.tsx';
import type { IconName } from '../content/icons.ts';
import '../css/stuff-act.css';

export function StuffBlockAct(props: { readonly icon: IconName; readonly label: string; readonly onClick: () => void; readonly part?: `${string}.${string}` }): JSX.Element {
  return (
    <div data-kit="rb-stuff-act">
      <Button part={props.part ?? 'block.stuff.act'} size="xs" variant="ghost" icon={props.icon} onClick={() => props.onClick()}>
        {props.label}
      </Button>
    </div>
  );
}
