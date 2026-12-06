// `wisp.stuff.guestHead` (ADR-0181, the owner's pick B): while a task has a live guest link, a boxed *Guest · live*
// button in its head, its own icon (a globe: a link anyone may open) and its words beside it, that pops the link's panel
// (a sheet on a phone, where the top bar shows the globe alone). Nothing while there's no live link.
import type { EntityKey } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Popover, useSignal } from '@wisp/ui';
import { createSignal, Show, type JSX } from 'solid-js';
import { GuestPanel } from './GuestPanel.tsx';
import { liveLink, slotOf } from './model.ts';
import '../i18n/lazy.ts';

export default function GuestHead(props: ExtensionProps): JSX.Element {
  const c = props.client;
  const key = (): EntityKey | undefined => (props.id ?? props.session?.()?.id) as EntityKey | undefined;
  const row = (): unknown => props.session?.();
  const [open, setOpen] = createSignal(false);
  const live = (): boolean => !!liveLink(slotOf(row()), Date.now());
  return (
    <Show when={live() && key()} keyed>
      {(k) => (
        <Popover
          part="guest.head"
          // the browser's head: boxed, its words beside the globe; a phone's top bar holds icons only (the bar's `form`)
          trigger={props.form === 'icon' ? { icon: 'web', 'aria-label': c.t('stuff.guest.live') } : { label: c.t('stuff.guest.live'), icon: 'web', variant: 'outline', size: 'sm' }}
          title={c.t('stuff.guest.title')}
          placement="bottom-end"
          open={open()}
          onOpenChange={setOpen}
        >
          <GuestPanel client={c} session={k} onDone={() => setOpen(false)} />
        </Popover>
      )}
    </Show>
  );
}
