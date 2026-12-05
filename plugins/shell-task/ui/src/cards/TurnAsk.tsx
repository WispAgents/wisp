// `shell-task.ask`, under the task's last turn (`shell.turn:foot`, the turn's key as its id): the agent's live
// question or a tool's approval, in the feed with the turns, so a long one scrolls like the rest (pinned over the
// reply box it took the phone's screen and couldn't scroll). Before a first turn it's over the reply box (TaskFoot).
import { Show, createMemo, type JSX } from 'solid-js';
import { entityKey, ownerOf, type EntityKey } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { useSignal } from '@wisp/ui';
import { useShell } from '../shell.ts';
import { KIND } from '../types.ts';
import { answer } from '../foot/answer.ts';
import { askOf, lastTurnOf } from '../foot/model.ts';
import { AskCard } from './AskCard.tsx';

const bare = (k: string): string => k.slice(k.indexOf(':') + 1);

export default function TurnAsk(props: ExtensionProps): JSX.Element {
  const shell = useShell();
  const c = props.client;
  const turnKey = (props.id ?? '') as EntityKey;
  const taskId = (): string => bare(String(props.session?.()?.id ?? ''));
  const taskKey = (): EntityKey => entityKey(ownerOf(turnKey), taskId()) as EntityKey;
  const turns = useSignal(c.entities.list<unknown>('turn'));
  const last = createMemo(() => !!taskId() && lastTurnOf(turns() as readonly unknown[], taskId()) === bare(turnKey));
  const row = createMemo(() => (last() ? useSignal(c.entities.row<unknown>(KIND.session, taskKey())) : () => undefined));
  const ask = createMemo(() => askOf(row()()));
  const reply = (text: string, askId: string): void => {
    void c.run(answer, { key: taskKey(), id: taskId(), text, askId }).catch(() => undefined);
  };
  return <Show when={ask()}>{(a) => <AskCard ask={a()} t={shell.t} onAnswer={(text) => reply(text, a().id)} />}</Show>;
}
