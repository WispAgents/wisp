// Share with guest… (ADR-0181): the task's ⋯ menu item opens the link's panel as the shell's overlay (a dialog, a
// sheet on a phone), the same panel the head's Guest · live button pops.
import type { PluginClient } from '@wisp/client';
import type { JSX } from 'solid-js';
import { GuestPanel } from './GuestPanel.tsx';
import type { ShareParams } from '../share/params.ts';
import '../i18n/lazy.ts';

export default function GuestDialog(props: { client: PluginClient; params: ShareParams }): JSX.Element {
  return <GuestPanel client={props.client} session={props.params.session} />;
}
