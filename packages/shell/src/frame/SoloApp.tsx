// A side pane alone in its own window (ADR-0182: `?window=side`, Design mode undocked): the pane, its dialogs and
// toasts; no list, no task, no switcher. Loaded only by such a window (App.tsx).
import type { JSX } from 'solid-js';
import { SoloPane, Toasts } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { ClientsProvider, type Clients } from '../slot.tsx';
import { SidePane } from './Panes.tsx';
import { Overlays } from './Overlays.tsx';

export default function SoloApp(props: { readonly clients: Clients }): JSX.Element {
  const shell = useShell();
  return (
    <ClientsProvider value={props.clients}>
      <SoloPane label={shell.t('shell.side')}>
        <SidePane />
      </SoloPane>
      <Overlays />
      <Toasts toaster={shell.toast} />
    </ClientsProvider>
  );
}
