// `wisp.ship.dock` (owner's pick A, 2026-12-03, design/mobile.md §Task): on a phone, the task's PR rides on its reply box
// (`shell.task:foot`), one line with its state and Merge, always in reach; the strip over the turns gives way to it there
// (it scrolled away with them, so a long task hid its PR). A tap opens the whole card in a sheet. Nothing on a desktop.
import { Show, type JSX } from 'solid-js';
import type { EntityKey } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Strip } from './PrStrip.tsx';
import { useShell } from './shell.ts';

export default function PrDock(props: ExtensionProps): JSX.Element {
  const key = (): EntityKey | undefined => (props.id ?? props.session?.()?.id) as EntityKey | undefined;
  const phone = useShell().platform.phone;
  return (
    <Show when={phone && key()} keyed>
      {(k) => <Strip client={props.client} k={k} dock />}
    </Show>
  );
}
