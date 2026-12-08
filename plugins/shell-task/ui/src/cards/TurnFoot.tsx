// `shell-task.turn`, under each turn (`shell.turn:foot`, the turn's key as its id): why it stopped (HaltCard), what
// holds it (HeldCard), what moved in the CLI since the last turn (WhatChanged) and its subagents' share. The turn
// and its siblings are the task's `turn` rows; the plan shares are wisp.budget's, in the turn's ext slot.
import { Show, createMemo, createResource, type JSX } from 'solid-js';
import { defineCommand, entityKey, ownerOf, type EntityKey } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Stack, useSignal } from '@wisp/ui';
import { useShell } from '../shell.ts';
import { fileUrl } from '../editor.ts';
import { HaltCard } from './HaltCard.tsx';
import { HeldCard } from './HeldCard.tsx';
import { agentsOf, type AgentStats } from './agents.ts';
import { cwdOf, docOf, haltOf, heldOf, whatChanged, type TurnDoc } from './model.ts';
import { Receipt } from './Receipt.tsx';
import { TurnDelegations } from './TurnDelegations.tsx';
import { handoffTargets, limitTarget, type AgentLike, type PlanLike, type Target } from './vendors.ts';
import { WhatChanged } from './WhatChanged.tsx';
import { openContinue } from '../continue/open.ts';
import { onHoldRefusal } from '../hold-toast.ts';

const bare = (k: string): string => k.slice(k.indexOf(':') + 1);

/** Start now / Skip on a held turn (v1 hold.js): the card goes at once, the turn starting (the same turn: runtime's
 *  `release_held`) or stopped, and the task with it; a refusal puts them back. */
const release = defineCommand<{ key: EntityKey; turnId: string; action: 'start' | 'skip' | 'without' }>({
  id: 'runtime.release',
  owner: (a) => a.key,
  wire: (a) => ({ id: bare(a.key), turnId: a.turnId, action: a.action }),
  optimistic: (base, a) => {
    const key = entityKey(ownerOf(a.key), a.turnId);
    const turn = base.peek<{ body?: { status?: unknown } }>('turn', key);
    const going = a.action !== 'skip';
    const status = going ? 'running' : 'stopped';
    // a start counts its time from now (the held turn's own start is when it was held)
    const now = Date.now();
    const at = (root: string): { op: 'add'; path: string; value: unknown }[] => [
      { op: 'add', path: `${root}/status`, value: status },
      ...(going ? [{ op: 'add' as const, path: `${root}/started_at`, value: now }] : []),
    ];
    return [
      ...(turn ? [{ e: 'turn', id: key, op: 'patch' as const, ops: [...at(''), ...(turn.body?.status !== undefined ? at('/body') : [])] }] : []),
      { e: 'session', id: a.key, op: 'patch' as const, ops: [{ op: 'add' as const, path: '/state', value: going ? 'running' : 'done' }] },
    ];
  },
});
const signIn = defineCommand<{ key: EntityKey; turnId: string }>({ id: 'runtime.signIn', owner: (a) => a.key, wire: (a) => ({ id: bare(a.key), turnId: a.turnId }), optimistic: 'none', pending: 'Sign in' });
const followUp = defineCommand<{ key: EntityKey; text: string; run?: { agent: string; model?: string }; confirmLimit?: boolean }>({
  id: 'runtime.followUp',
  owner: (a) => a.key,
  wire: (a) => ({ id: bare(a.key), text: a.text, ...(a.run && { run: { agent: a.run.agent, ...(a.run.model && { model: a.run.model }) } }), ...(a.confirmLimit && { confirmLimit: true }) }),
  optimistic: 'none',
  pending: 'the card’s buttons, locked at once',
});
const addLater = defineCommand<{ key: EntityKey; sessionId: string; text: string; at: number }>({ id: 'later.add', owner: (a) => a.key, wire: (a) => ({ sessionId: a.sessionId, text: a.text, at: a.at }), optimistic: 'none', pending: 'Wait until' });
const agents = defineCommand<{ key: EntityKey }, AgentLike[]>({ id: 'runtime.agents', owner: (a) => a.key, wire: () => ({}), optimistic: 'none', pending: 'the hand-off buttons' });
/** One harness's plan windows (wisp.budget), for ranking the limit card's hand-off by what each has left. */
const plansOf = defineCommand<{ key: EntityKey; agent: string }, PlanLike[]>({ id: 'budget.view', owner: (a) => a.key, wire: (a) => ({ agent: a.agent }), optimistic: 'none', pending: 'the hand-off button' });
/** v1's words for carrying on after a limit (server/later.js LIMIT_CARRY_ON). */
const CARRY_ON = 'Carry on from where the last run stopped at the usage limit.';

export default function TurnFoot(props: ExtensionProps): JSX.Element {
  const shell = useShell();
  const t = shell.t;
  const c = props.client;
  const turnKey = (props.id ?? '') as EntityKey;
  const row = useSignal(c.entities.row<unknown>('turn', turnKey));
  const all = useSignal(c.entities.list<unknown>('turn'));
  const doc = createMemo((): TurnDoc | undefined => docOf(row()));
  const task = (): { id: string; agent: string; [k: string]: unknown } | undefined => props.session?.();
  const taskKey = (): EntityKey => entityKey(ownerOf(turnKey), bare(String(task()?.id ?? ''))) as EntityKey;
  const siblings = createMemo((): TurnDoc[] => {
    const sid = bare(String(task()?.id ?? ''));
    return (all() as unknown[]).map(docOf).filter((d): d is TurnDoc => !!d && (d as { sessionId?: string }).sessionId === sid);
  });
  const halt = createMemo(() => {
    const d = doc();
    return d ? haltOf(d) : null;
  });
  // the harnesses set up here, asked once a refused or limited turn shows
  const [set] = createResource(
    () => (halt()?.kind === 'refused' || halt()?.kind === 'limit' ? turnKey : undefined),
    () => c.run(agents, { key: taskKey() }).catch(() => [] as AgentLike[]),
  );
  const from = (): string => doc()?.agent ?? String(task()?.agent ?? '');
  // a limit: each other harness's plan windows, read once, so the hand-off goes where there's room (check-in 50).
  // A read that fails counts as unknown: the harness keeps its place after the ones known to have room
  const [plans] = createResource(
    () => (halt()?.kind === 'limit' && set() ? (set() ?? []).filter((a) => a.available && a.id !== from()) : undefined),
    async (list) => {
      const read = await Promise.all(list.map((a) => c.run(plansOf, { key: taskKey(), agent: a.id }).then((p) => [a.id, p] as const, () => [a.id, [] as PlanLike[]] as const)));
      return Object.fromEntries(read) as Record<string, readonly PlanLike[]>;
    },
  );
  const targets = (): Target[] => {
    const h = halt();
    const list = set() ?? [];
    if (h?.kind === 'refused') return handoffTargets({ from: h.agent || from(), fromModel: h.model, ...(h.vendor && { vendor: h.vendor }), agents: list });
    const one = h?.kind === 'limit' ? limitTarget(from(), list, plans() ?? {}, Date.now()) : undefined;
    return one ? [one] : [];
  };
  // the harnesses the shell knows, followed (a harness plugin that registers later names its runs)
  const harnesses = useSignal(shell.harnesses());
  const nameOf = (agent: string): string => harnesses().find((x) => x.id === agent)?.name ?? (set() ?? []).find((a) => a.id === agent)?.name ?? agent;
  // a held item's file, in the editor Settings → General names (v1 openInEditor): relative to the task's folder
  const editor = useSignal(c.entities.row<{ value?: unknown }>('setting', entityKey(c.home, 'settings.editor')));
  const openUrl = (file: string): string | undefined => (file ? fileUrl(String(editor()?.value ?? ''), cwdOf(task() as never), file) : undefined);
  const openFile = (file: string): void => {
    const url = openUrl(file);
    if (url) shell.platform.openExternal(url);
  };
  const quiet = (p: Promise<unknown>): void => {
    p.catch(() => {}); // the shell's onError toasts it
  };
  return (
    <Show when={doc()}>
      {(d) => (
        <Stack gap="2" part="turn.foot">
          <TurnDelegations client={c} turnKey={turnKey} doc={d()} nameOf={nameOf} />
          <Show when={heldOf(d(), t, nameOf(d().agent ?? ''))}>
            {(h) => (
              <HeldCard
                held={h()}
                t={t}
                onStart={() => quiet(c.run(release, { key: taskKey(), turnId: d().id, action: 'start' }))}
                onSkip={() => quiet(c.run(release, { key: taskKey(), turnId: d().id, action: 'skip' }))}
                onWithout={() => quiet(c.run(release, { key: taskKey(), turnId: d().id, action: 'without' }))}
                {...(!!openUrl(h().items?.[0]?.file ?? '') && { onOpen: openFile })}
              />
            )}
          </Show>
          <Show when={halt()}>
            {(h) => (
              <HaltCard
                halt={h()}
                name={nameOf(from())}
                t={t}
                targets={targets()}
                nameOf={nameOf}
                onHand={(to) => {
                  // the refused prompt again, or carry on after the limit, on the other harness: through Continue on…,
                  // on that harness and model, so you see what carries over first (ADR-0125: one way to hand a task on)
                  const text = h().kind === 'refused' ? ((d() as { prompt?: string }).prompt ?? '') : CARRY_ON;
                  openContinue(c, { key: taskKey(), agent: to.agent, ...(to.model && { model: to.model }), ...(text && { text }) });
                }}
                onWait={(until) =>
                  // v1 limitCard Wait until: the carry-on follow-up, scheduled for the reset (wisp.later)
                  c.run(addLater, { key: taskKey(), sessionId: bare(String(task()?.id ?? '')), text: CARRY_ON, at: until })
                }
                onSignIn={() => {
                  quiet(c.run(signIn, { key: taskKey(), turnId: d().id }));
                  shell.navigate({ t: 'openOverlay', overlay: { kind: 'viewer', id: 'shell-settings.sheet' as never, params: { pane: 'agents', ...(from() && { filter: from(), act: 'signIn' }) } } });
                }}
                onRetry={() => {
                  const text = (d() as { prompt?: string }).prompt ?? '';
                  void c.run(followUp, { key: taskKey(), text }).catch((err: unknown) =>
                    onHoldRefusal(shell, err, () => quiet(c.run(followUp, { key: taskKey(), text, confirmLimit: true }))),
                  );
                }}
              />
            )}
          </Show>
          <Show when={whatChanged(siblings(), d(), nameOf(from()))}>{(line) => <WhatChanged line={line()} t={t} />}</Show>
          {/* its receipt is in the trail now, after the token count (TrailReceipt, ADR-0095) */}
          {/* where the tokens went: Claude Code's own subagents, by type and model (v1 turns.js agentsHtml) */}
          <Show when={agentsOf(d().stats as AgentStats | null | undefined, t)}>{(a) => <Receipt line={a()} part="turn.agents" />}</Show>
        </Stack>
      )}
    </Show>
  );
}
