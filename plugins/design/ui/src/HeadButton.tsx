// `design.head`: Design in the open task's head (the owner's mock B): the stage beside the chat, pressed while it's
// there; undocked, it brings that window forward. Not on a phone (no room for both), and only with Design mode on.
// It also puts the stage back when its undocked window docks or closes.
import { Show, createMemo, onCleanup, type JSX } from 'solid-js';
import type { ExtensionProps } from '@wisp/shell/contract';
import { useShell } from '@wisp/shell';
import { HeadButton as Button, useSignal } from '@wisp/ui';
import { designOpen, openDesign } from './open.ts';
import { onDocked, undocked } from './dock.ts';
import { designOn } from './setting.ts';
import { keyOf } from './row.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

export default function HeadButton(props: ExtensionProps): JSX.Element {
  const shell = useShell();
  const nav = useSignal(shell.nav);
  const on = useSignal(designOn(props.client));
  const away = useSignal(undocked);
  const task = createMemo(() => {
    const id = props.id ?? props.session?.()?.id;
    return id ? keyOf(props.client, String(id)) : undefined;
  });
  const phone = shell.platform.phone || shell.platform.mobile;
  // the stage came back from its own window: beside its task again, when that task is this head's (the one open)
  onCleanup(onDocked(props.client.scope, (k) => k === task() && openDesign(shell, shell.nav(), k, false)));
  return (
    <Show when={on() && !phone && task()}>
      {(k) => {
        const open = (): boolean => designOpen(nav(), k());
        const out = (): boolean => away().has(k());
        return (
          <Button
            part="design.head"
            icon={out() ? 'undock' : 'design'}
            text={out() ? t('design.head.undockedShort') : t('design.title')}
            label={open() ? t('design.head.close') : out() ? t('design.head.undocked') : t('design.head.open')}
            pressed={open() || out()}
            onClick={() => openDesign(shell, nav(), k())}
          />
        );
      }}
    </Show>
  );
}
