// A delegate's feed inside its lead's, one level deep (ADR-0221 §4): the subagent's newest turn as the new feed draws
// it, Quiet, watched only while it's open (its task's topic, freed when it closes). A hand-off of its own stays one row
// here (no plugin draws it inline): deeper opens its task. Loaded with import() through `@wisp/shell`'s SubtaskFeed.
import { createMemo, onCleanup, Show, type JSX } from 'solid-js';
import { ownerOf, type EntityKey } from '@wisp/client';
import { Box, Text, useSignal } from '@wisp/ui';
import '../i18n/lazy.ts';
import { useShell } from '../context.tsx';
import { FeedView } from './FeedView.tsx';
import { stepOpen } from './step-open.ts';
import { NO_EVENTS, eventsByTurn } from './turn-events.ts';
import { useTurnFeed } from './turn-feed.ts';
import type { EventRow, TurnRow } from './task-rows.ts';

export interface SubtaskFeedProps {
  /** the delegate's task, `<peer>:<id>` */
  readonly task: EntityKey;
}

const NO_FIGURES = new Map<string, { readonly plus: number; readonly minus: number }>();

export default function SubtaskFeed(props: SubtaskFeedProps): JSX.Element {
  const shell = useShell();
  const t = shell.t;
  const key = props.task;
  const peer = ownerOf(key);
  const bare = key.slice(key.indexOf(':') + 1);
  // its topic while this is open: the lead's page doesn't hold its delegates' events
  const scope = shell.client.scope.child(`subtask:${key}`);
  onCleanup(() => scope.dispose());
  shell.client.peers.watch(peer, `session:${bare}`, scope);
  const allTurns = useSignal(shell.client.entities.list<TurnRow>('turn'));
  const allEvents = useSignal(shell.client.entities.list<EventRow | readonly EventRow[]>('event'));
  const byTurn = createMemo<Map<string, readonly EventRow[]>>((prev) => eventsByTurn(allEvents(), prev));
  // its newest turn (a delegate usually has one; a follow-up sent to it makes another)
  const turn = createMemo((): TurnRow | undefined => {
    let best: TurnRow | undefined;
    for (const r of allTurns()) if (r.session_id === bare && (!best || r.idx > best.idx)) best = r;
    return best;
  });
  const turnId = createMemo(() => turn()?.id);
  // set in like the subagent rows above it (the card's row padding), a step below them
  return (
    <Box padX="6" padY="2">
      <Show
        when={turnId()}
        keyed
        fallback={
          <Text size="sm" tone="faint">
            {t('shell.feed.subtaskLoading')}
          </Text>
        }
      >
        {(id) => <SubTurn id={id} bare={bare} peer={peer} turn={turn} events={() => byTurn().get(id) ?? NO_EVENTS} />}
      </Show>
    </Box>
  );
}

function SubTurn(props: {
  readonly id: string;
  readonly bare: string;
  readonly peer: ReturnType<typeof ownerOf>;
  readonly turn: () => TurnRow | undefined;
  readonly events: () => readonly EventRow[];
}): JSX.Element {
  const shell = useShell();
  const open = stepOpen();
  const status = (): string => props.turn()?.status ?? '';
  const endedAt = (): number | undefined => props.turn()?.body.endedAt ?? undefined;
  const f = useTurnFeed({
    turnId: props.id,
    taskId: props.bare,
    peer: props.peer,
    events: props.events,
    status,
    endedAt,
    density: () => 'quiet',
    thinking: () => false,
    open,
    onNotice: (fn) => shell.client.peers.onNotice(fn),
  });
  return (
    <FeedView
      feed={f.feed}
      rows={f.rows}
      version={f.version}
      streaming={f.streaming}
      running={() => status() === 'running' || status() === 'starting'}
      took={() => {
        const end = endedAt();
        const start = props.turn()?.started_at;
        return end !== undefined && start !== undefined && end > start ? end - start : undefined;
      }}
      density={() => 'quiet'}
      finals={() => []}
      figures={() => NO_FIGURES}
      env={undefined}
      open={open}
      whole={undefined}
      here={(s) => s}
      chat
      t={shell.t}
    />
  );
}
