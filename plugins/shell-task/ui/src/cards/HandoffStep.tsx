// `shell-task.handoff`, on `shell.turn:step` (the turn's key as its id): the step where the lead handed work to
// subagents ("Delegated to a, b"), drawn where it happened in the feed. Its row says who (their harnesses' faces), how
// they stand ("1 done · 1 failed") and how long the longest took; opened, a row per subagent with what it does now or
// came back with, one click from its task. It opens by itself while one works or one needs a look, and folds once all
// are done; a click keeps it as you left it (owner's pick A, 2026-12-11: the card at the turn's foot is gone).
import { createEffect, createMemo, createSignal, For, onCleanup, Show, type JSX } from 'solid-js';
import { entityKey, ownerOf, type EntityKey } from '@wisp/client';
import { Avatar, AvatarStack, IconButton, ListRow, Pill, Stack, StepSummary, TeamPlace, TeamTime, Text, TimelineStep, useSignal } from '@wisp/ui';
import { SubtaskFeed, type ExtensionProps, type TurnStepRef } from '@wisp/shell';
import { useShell } from '../shell.ts';
import '../i18n/lazy.ts';
import { delegationRows, delegationTime, handoffOpens, handoffRecords, handoffTally, handoffTime, type DelegationSessionLike } from './delegations.ts';
import { docOf, type TurnDoc } from './model.ts';

const TICK_MS = 1000;

export default function HandoffStep(props: ExtensionProps): JSX.Element {
  const shell = useShell();
  const t = shell.t;
  const c = props.client;
  const turnKey = (props.id ?? '') as EntityKey;
  const step = (): TurnStepRef => props.step?.() ?? { kind: 'agent', anchor: '' };
  const harnesses = useSignal(shell.harnesses());
  const sessions = useSignal(c.entities.list<DelegationSessionLike>('session'));
  const turnRow = useSignal(c.entities.row<unknown>('turn', turnKey));
  const allTurns = useSignal(c.entities.list<unknown>('turn'));
  // every turn of the lead: the records it still owes move to its next turn, the step stays here
  const turns = createMemo((): TurnDoc[] => {
    const sid = (docOf(turnRow()) as { sessionId?: string } | undefined)?.sessionId;
    if (!sid) return [];
    return (allTurns() as unknown[]).map(docOf).filter((d): d is TurnDoc => !!d && (d as { sessionId?: string }).sessionId === sid);
  });
  const nameOf = (agent: string): string => harnesses().find((h) => h.id === agent)?.name ?? agent;
  const logoOf = (agent: string): string | undefined => harnesses().find((h) => h.id === agent)?.logo;
  const rows = createMemo(() => delegationRows(handoffRecords(step(), turns(), docOf(turnRow())?.id ?? ''), sessions(), nameOf, t));
  // a running one's time counts each second; nothing ticks once all are done
  const [now, setNow] = createSignal(c.scope.timers.now());
  const running = createMemo(() => rows().some((r) => r.running));
  createEffect(() => {
    if (!running()) return;
    setNow(c.scope.timers.now());
    const stop = c.scope.interval(TICK_MS, () => setNow(c.scope.timers.now()));
    onCleanup(stop);
  });
  // open by itself while one works or needs a look; once clicked, as you left it
  const [picked, setPicked] = createSignal<boolean | undefined>();
  const open = (): boolean => picked() ?? handoffOpens(rows());
  const label = (): string => {
    const r = rows();
    // up to three named, as the text frontends say it (QA r3: "2 subagents" here, "a, b" in the TUI and attach)
    return r.length >= 1 && r.length <= 3 ? t('shell-task.handoff.one', { name: r.map((x) => x.name).join(', ') }) : t('shell-task.handoff.other', { n: r.length });
  };
  const openTask = (sessionId: string): void => {
    shell.navigate({ t: 'openTask', id: entityKey(ownerOf(turnKey), sessionId) as never });
  };
  // a subagent's row opens its feed here, one level deep (ADR-0221 §4); its task is the arrow beside it
  const [inline, setInline] = createSignal<ReadonlySet<string>>(new Set());
  const toggleInline = (id: string): void => {
    const next = new Set(inline());
    if (!next.delete(id)) next.add(id);
    setInline(next);
    // a card the reader opened a subagent in never folds under them when the last one is done
    setPicked(true);
  };
  const summary = (): JSX.Element => {
    const ms = handoffTime(rows(), now());
    return (
      <StepSummary part="turn.handoff.summary">
        <AvatarStack part="turn.handoff.faces" items={rows().map((r) => ({ name: r.name, src: logoOf(r.agent) }))} />
        <For each={handoffTally(rows())}>
          {(x) => (
            <Pill part="turn.handoff.tally" tone={x.tone} dot live={x.outcome === 'working'} size="sm">
              {t(`shell-task.handoff.${x.outcome}`, { n: x.n })}
            </Pill>
          )}
        </For>
        <Show when={ms !== undefined}>
          <TeamTime part="turn.handoff.time" ms={ms ?? 0} />
        </Show>
        {/* folded, it still says what the one at work does now, as the mocks do (QA #15) */}
        <Show when={!open() && rows().find((r) => r.doing)?.doing}>
          {(d) => (
            <Text size="sm" tone="accent-ink" truncate part="turn.handoff.doing">
              {d()}
            </Text>
          )}
        </Show>
      </StepSummary>
    );
  };
  const detail = (): JSX.Element => (
    <Stack gap="1" part="turn.handoff.rows" aria-label={t('shell-task.delegations.title')}>
      <For each={rows()}>
        {(r) => {
          const ms = (): number | undefined => delegationTime(r, now());
          const row = (): JSX.Element => (
            <ListRow
              part="turn.delegation"
              title={r.name}
              lead={<Avatar part="turn.delegation.harness" name={r.name} {...((src) => (src ? { src } : {}))(logoOf(r.agent))} size="sm" shape="square" />}
              sub={
                <>
                  <Show when={r.place}>{(p) => <TeamPlace part="turn.delegation.place" name={p()} icon="server" away title={p()} />}</Show>
                  {r.line}
                </>
              }
              subTone={r.live ? 'accent-ink' : r.tone === 'bad' || r.tone === 'warn' ? 'warn' : 'muted'}
              pills={
                <Pill tone={r.tone} dot live={r.live} size="sm">
                  {r.status}
                </Pill>
              }
              {...(ms() !== undefined && { time: <TeamTime part="turn.delegation.time" ms={ms() ?? 0} /> })}
              {...(r.openable && { onOpen: () => toggleInline(r.id) })}
              {...(r.openable && { actions: <IconButton part="turn.delegation.openTask" icon="arrow" variant="ghost" size="sm" label={t('shell-task.handoff.openTask')} onClick={() => openTask(r.id)} /> })}
            />
          );
          return (
            <>
              {row()}
              <Show when={inline().has(r.id)}>
                <SubtaskFeed task={entityKey(ownerOf(turnKey), r.id)} />
              </Show>
            </>
          );
        }}
      </For>
    </Stack>
  );
  return (
    <Show
      when={rows().length > 0}
      // its records aren't here (another wisp's, or gone): the step as the shell draws an agent step
      fallback={<TimelineStep icon="agent" label={step().label ?? ''} kind="agent" anchor={step().anchor} />}
    >
      <TimelineStep
        part="turn.handoff"
        icon="agent"
        label={label()}
        kind="agent"
        anchor={step().anchor}
        summary={summary()}
        expanded={open()}
        onToggle={() => setPicked(!open())}
        detail={detail}
      />
    </Show>
  );
}
