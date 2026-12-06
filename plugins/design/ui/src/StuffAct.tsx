// `design.stuff`, under a `stuff` block in an answer (`shell.block:stuff`, the item's id): Edit in Design mode on an
// app, with Design mode on and on a computer. It opens `design.edit` for the item.
import { Show, type JSX } from 'solid-js';
import type { ExtensionProps } from '@wisp/shell/contract';
import { useShell } from '@wisp/shell';
import { StuffBlockAct, useSignal } from '@wisp/ui';
import { EDIT_ID } from './ids.ts';
import { keyOf } from './row.ts';
import { designOn } from './setting.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

export default function StuffAct(props: ExtensionProps): JSX.Element {
  const shell = useShell();
  const on = useSignal(designOn(props.client));
  const key = props.id ? keyOf(props.client, props.id) : undefined;
  const row = key ? useSignal(props.client.entities.row<{ kind?: string }>('stuff.item', key)) : () => undefined;
  const phone = shell.platform.phone || shell.platform.mobile;
  return (
    <Show when={on() && !phone && key && row()?.kind === 'app'}>
      <StuffBlockAct part="design.stuff" icon="design" label={t('design.edit.title')} onClick={() => props.client.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: EDIT_ID as never, params: { key: key as string } } })} />
    </Show>
  );
}
