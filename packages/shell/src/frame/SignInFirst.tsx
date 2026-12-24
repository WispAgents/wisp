// The follow-up's harness signed out: its sign-in over the reply box, before the message fails for it (outside users
// moved a task to a harness nobody had signed in to, 2026-12-24). Loaded after the page (lazy): no first screen has it.

import { Show, type JSX } from 'solid-js';
import { Callout, Stack } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { Slot } from '../slot.tsx';
import { signInBefore } from './sign-in-before.ts';
import { useHarnessRows, useSignedOut } from './runner.ts';

export default function SignInFirst(props: { readonly peer: string; readonly agent: string; readonly last: Parameters<typeof signInBefore>[2] }): JSX.Element {
  const shell = useShell();
  const out = useSignedOut(shell.client, () => props.peer, useHarnessRows(shell.client.entities, () => props.peer));
  return (
    <Show when={signInBefore(props.agent, out(), props.last)}>
      {(id) => (
        <Stack padY="3">
          <Callout part="task.signin" tone="warn" icon="lock">
            <Slot input="shell.runner:signin" id={id()} layout="stack" />
          </Callout>
        </Stack>
      )}
    </Show>
  );
}
