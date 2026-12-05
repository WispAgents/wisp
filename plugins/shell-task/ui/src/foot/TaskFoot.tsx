// `shell-task.foot`: over the reply box, the agent's question only while its task has no turn yet. Once it has one the
// question is in the feed, under the last turn (cards/TurnAsk.tsx): pinned here, a long one pushed the reply box off a
// phone and couldn't scroll. The queued follow-ups are shell-composer's, inside the reply box.
import { Show, createMemo, type JSX } from 'solid-js';
import type { EntityKey } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Stack, useDerived, useSignal } from '@wisp/ui';
import { AskCard } from '../cards/AskCard.tsx';
import { useShell } from '../shell.ts';
import { keyOf } from '../open-task.ts';
import { KIND } from '../types.ts';
import { answer } from './answer.ts';
import { askOf, lastTurnOf } from './model.ts';

export { answer } from './answer.ts';

const bare = (key: string): string => key.slice(key.indexOf(':') + 1);

export default function TaskFoot(props: ExtensionProps): JSX.Element {
  const shell = useShell();
  const t = shell.t;
  // useDerived (round 324): a bare id is keyed by the home peer from the peer list, an alien signal
  const key = useDerived((): EntityKey | undefined => {
    const id = props.id ?? props.session?.()?.id;
    return id ? (keyOf(shell.client, id) as EntityKey | undefined) : undefined;
  });
  const row = createMemo(() => {
    const k = key();
    return k ? useSignal(props.client.entities.row<unknown>(KIND.session, k)) : () => undefined;
  });
  const turns = useSignal(props.client.entities.list<unknown>('turn'));
  const noTurn = createMemo(() => {
    const k = key();
    return !!k && !lastTurnOf(turns() as readonly unknown[], bare(k));
  });
  const ask = createMemo(() => (noTurn() ? askOf(row()()) : undefined));
  const reply = (text: string, askId: string): void => {
    const k = key();
    if (k) void props.client.run(answer, { key: k, id: bare(k), text, askId }).catch(() => undefined);
  };
  return (
    <Stack gap="2" part="task.foot">
      <Show when={ask()}>{(a) => <AskCard ask={a()} t={t} onAnswer={(text) => reply(text, a().id)} />}</Show>
    </Stack>
  );
}
