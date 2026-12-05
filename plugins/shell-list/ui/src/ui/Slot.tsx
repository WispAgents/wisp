// The extensions other plugins attach to one of the list's inputs (shell.row:hover, shell.list:top…),
// resolved by the shell (overrides, disable, attach, order) and filtered by their own `if`. Rendered
// through the kit's ExtensionSlot, so one extension that throws renders nothing and the rest stay.

import { createMemo, Show, type JSX } from 'solid-js';
import { ExtensionSlot, useSignal, type ExtensionOutput } from '@wisp/ui';
import type { PluginClient } from '@wisp/client';
import { usePluginClient } from '@wisp/shell';
import type { ExtensionProps, InputId } from '@wisp/shell/contract';
import { useEnv } from './env.ts';

type SessionOf = NonNullable<ExtensionProps['session']>;

export function Slot(props: { readonly input: InputId; readonly session?: SessionOf; readonly layout?: 'inline' | 'stack' | 'contents' }): JSX.Element {
  const env = useEnv();
  // through useSignal (round 324): the registry is alien signals, so an extension attached after the list painted (a
  // plugin's later part, one switched on) shows on the rows already there, and one switched off goes
  const resolved = useSignal(env.shell.extensions(props.input));
  // each extension gets its own plugin's client, as the shell's Slot gives it (ADR-0168: shell-task's card defines
  // a store, which a plugin may only do under its own name); the list's client where no shell provides them (its tests)
  const clientOf = (plugin: string): PluginClient => {
    try {
      return usePluginClient(plugin);
    } catch {
      return env.client;
    }
  };
  const outputs = createMemo<readonly ExtensionOutput[]>(() =>
    resolved()
      .map((ext) => {
        const p: ExtensionProps = { client: clientOf(ext.plugin), config: ext.config, ...(props.session ? { session: props.session } : {}) };
        return { ext, p };
      })
      .filter(({ ext, p }) => ext.def.if?.(p) ?? true)
      .map(({ ext, p }) => ({ id: ext.id, render: () => ext.def.component(p) })),
  );
  // nothing applies to this row: no box at all (v1's row has no element there; qa/parity.mjs compares the tree)
  return (
    <Show when={outputs().length > 0}>
      <ExtensionSlot input={props.input as `${string}.${string}`} extensions={outputs()} layout={props.layout ?? 'inline'} gap="2" />
    </Show>
  );
}

/** Whether anything is attached to an input (a row skips the slot's box when not). */
export function hasExtensions(input: InputId): () => boolean {
  const env = useEnv();
  const resolved = useSignal(env.shell.extensions(input));
  return () => resolved().length > 0;
}
