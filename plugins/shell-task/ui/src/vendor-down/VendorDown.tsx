// Vendor down on Home (ADR-0168, mock B of design/mockups/vendor-down.html): when one harness fails the same way on 3
// or more tasks in half an hour, a card leads Needs you: who isn't answering and why, the stuck tasks as chips (untick
// one to leave it where it is), the harnesses on other vendors as tiles with what their plan has left (the roomiest
// picked), and one Move button that says how many. Move is one `runtime.moveStuck`: each task gets Continue on…'s
// follow-up there, with its latest turn, and can go back the same way. Never by itself; Not now hides it until a task
// fails on that harness again. Off unless Settings → Vendor down is on. On the phone it leads the Tasks list instead
// (`where: 'list'`); Home doesn't show it there.
import { For, Show, createMemo, createResource, createSignal, onCleanup, type JSX } from 'solid-js';
import { computed, defineCommand, entityKey, type PeerId, type PluginClient, type PluginStore, type SettingRow } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Banner, Button, ChoiceTiles, Stack, Text, ToggleChips, Wrap, useSignal } from '@wisp/ui';
import { useShell } from '../shell.ts';
import type { AgentLike, PlanLike, Target } from '../cards/vendors.ts';
import { hidden, moveTargets, outagesOf, type Outage, type RowLike } from './model.ts';
import '../i18n/lazy.ts';

interface Moved {
  readonly moved: readonly string[];
  readonly skipped: readonly { readonly id: string; readonly why: string }[];
}
interface AgentRow extends AgentLike {
  readonly signedIn?: boolean;
}

const agentsOf = defineCommand<{ peer: PeerId }, AgentRow[]>({ id: 'runtime.agents', owner: (a) => a.peer, wire: () => ({}), optimistic: 'none', pending: 'the targets, read once the card shows' });
const plansOf = defineCommand<{ peer: PeerId; agent: string }, PlanLike[]>({ id: 'budget.view', owner: (a) => a.peer, wire: (a) => ({ agent: a.agent }), optimistic: 'none', pending: 'what each target has left' });
const moveStuck = defineCommand<{ peer: PeerId; agent: string; to: { agent: string; model?: string }; ids: string[] }, Moved>({
  id: 'runtime.moveStuck',
  owner: (a) => a.peer,
  wire: (a) => ({ agent: a.agent, to: { agent: a.to.agent, ...(a.to.model && { model: a.to.model }) }, ids: a.ids }),
  // the tasks' rows turn running as each follow-up starts (the server's patches); until then the button is pending
  optimistic: 'none',
  pending: 'the Move button, locked at once',
});

const SETTING = 'runtime.vendorDown';

type Dismissed = PluginStore<Record<string, number>>;
/** Not now's memory, one per client: the card mounts more than once (the phone keeps two lists), and a store is
 * defined once. */
const dismissedStores = new WeakMap<PluginClient, Dismissed>();
function dismissedOf(c: PluginClient): Dismissed {
  let s = dismissedStores.get(c);
  if (!s) {
    s = c.defineStore<Record<string, number>>({
      id: 'shell-task.vendorDownDismissed',
      version: 1,
      defaults: {},
      persist: true,
      check: (v) => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, number>) : undefined),
    });
    dismissedStores.set(c, s);
  }
  return s;
}
const TICK = 60_000;

export default function VendorDown(props: ExtensionProps & { readonly where?: 'home' | 'list' }): JSX.Element {
  const shell = useShell();
  const t = shell.t;
  const c = props.client;
  const peer = c.home;
  const phone = (): boolean => !!shell.platform.phone;
  // Home on a computer, the Tasks list on a phone: one place each
  const here = (): boolean => (props.where === 'list' ? phone() : !phone());
  const setting = c.entities.row<SettingRow>('setting', entityKey(peer, SETTING));
  const on = useSignal(computed(() => setting()?.value === true || setting()?.value === 'on'));
  const rows = useSignal(c.entities.list<RowLike>('session'));
  const dismissedStore = dismissedOf(c);
  const dismissed = useSignal(dismissedStore.value);
  // the window moves on its own: read the time again each minute (a failure 31 minutes old stops counting)
  const [now, setNow] = createSignal(c.scope.timers.now());
  const scope = c.scope.child('vendor-down');
  onCleanup(() => scope.dispose());
  scope.interval(TICK, () => setNow(c.scope.timers.now()));
  const outages = createMemo((): Outage[] => (on() && here() ? outagesOf(rows() as readonly RowLike[], now()).filter((o) => !hidden(o, dismissed() as Record<string, number>)) : []));
  return (
    <Show when={outages().length > 0}>
      <Stack gap="3" part="home.vendor-down">
        <For each={outages()}>{(o) => <OutageCard outage={o} peer={peer} onDismiss={() => dismissedStore.set((cur) => ({ ...(cur as Record<string, number>), [o.agent]: o.last }))} />}</For>
      </Stack>
    </Show>
  );

  function OutageCard(p: { readonly outage: Outage; readonly peer: PeerId; readonly onDismiss: () => void }): JSX.Element {
    const marks = useSignal(shell.harnesses());
    const nameOf = (id: string): string => marks().find((m) => m.id === id)?.name ?? id;
    const o = (): Outage => p.outage;
    const [agents] = createResource(
      () => o().agent,
      () => c.run(agentsOf, { peer: p.peer }).then((l) => l.map((a): AgentLike => ({ ...a, available: !!a.available && a.signedIn !== false })), () => [] as AgentLike[]),
    );
    const [plans] = createResource(
      () => agents(),
      async (list) => {
        const read = await Promise.all(
          list.filter((a) => a.available && a.id !== o().agent).map((a) => c.run(plansOf, { peer: p.peer, agent: a.id }).then((x) => [a.id, x] as const, () => [a.id, [] as PlanLike[]] as const)),
        );
        return Object.fromEntries(read) as Record<string, readonly PlanLike[]>;
      },
    );
    const targets = createMemo((): Target[] => moveTargets({ from: o().agent, fromModel: o().model, agents: agents() ?? [], plans: plans() ?? {}, now: now() }));
    const [picked, setPicked] = createSignal<string | undefined>();
    const target = (): Target | undefined => targets().find((x) => x.agent === picked()) ?? targets()[0];
    // unticked tasks stay where they are; a task that's no longer stuck simply leaves the chips
    const [left, setLeft] = createSignal<ReadonlySet<string>>(new Set());
    const ids = (): string[] => o().tasks.map((x) => x.id).filter((id) => !left().has(id));
    const [busy, setBusy] = createSignal(false);
    const name = (): string => nameOf(o().agent);
    const minutes = (): number => Math.max(1, Math.round((now() - o().since) / 60_000));
    const tile = (x: Target): string => {
      const left = x.left === undefined ? t('shell-task.vendorDown.unknown') : t('shell-task.vendorDown.left', { left: String(Math.round(x.left * 100)) });
      return x.model ? `${x.model} · ${left}` : left;
    };
    const move = (): void => {
      const to = target();
      if (!to || !ids().length || busy()) return;
      setBusy(true);
      c.run(moveStuck, { peer: p.peer, agent: o().agent, to: { agent: to.agent, ...(to.model && { model: to.model }) }, ids: ids() }).then(
        (r) => {
          setBusy(false);
          shell.toast.show(t('shell-task.vendorDown.moved', { n: String(r.moved.length), name: nameOf(to.agent) }), {
            tone: r.skipped.length ? 'error' : 'success',
            ...(r.skipped.length && { description: r.skipped.map((s) => s.why).join(' · ') }),
          });
        },
        () => setBusy(false), // the shell's toast says why
      );
    };
    return (
      <Banner part="home.vendor-down.card" tone="warn" icon="warn" title={t('shell-task.vendorDown.title', { name: name(), n: String(o().tasks.length) })}>
        <Stack gap="4">
          <Text size="sm" tone="muted">
            {t(`shell-task.vendorDown.why.${o().cls}`, { name: name(), minutes: String(minutes()) })}
          </Text>
          <ToggleChips
            part="home.vendor-down.tasks"
            label={t('shell-task.vendorDown.tasks')}
            disabled={busy()}
            items={o().tasks.map((x) => ({ value: x.id, label: x.title || x.id, on: !left().has(x.id) }))}
            onToggle={(id) =>
              setLeft((cur) => {
                const next = new Set(cur);
                if (next.has(id)) next.delete(id);
                else next.add(id);
                return next;
              })
            }
          />
          <Show
            when={targets().length > 0}
            fallback={
              <Text size="sm" tone="muted">
                {agents.loading ? t('shell-task.vendorDown.reading') : t('shell-task.vendorDown.none', { name: name() })}
              </Text>
            }
          >
            <ChoiceTiles
              part="home.vendor-down.targets"
              label={t('shell-task.vendorDown.to')}
              disabled={busy()}
              value={target()?.agent}
              onChange={setPicked}
              options={targets().map((x) => ({ value: x.agent, label: nameOf(x.agent), hint: tile(x) }))}
            />
          </Show>
          <Wrap gap="4" part="home.vendor-down.acts">
            <Button size="sm" variant="primary" part="home.vendor-down.move" disabled={!target() || !ids().length || busy()} loading={busy()} onClick={move}>
              {target() ? t('shell-task.vendorDown.move', { n: String(ids().length), name: nameOf(target()?.agent ?? '') }) : t('shell-task.vendorDown.moveNone', { n: String(ids().length) })}
            </Button>
            <Button size="sm" variant="ghost" part="home.vendor-down.later" disabled={busy()} onClick={() => p.onDismiss()}>
              {t('shell-task.vendorDown.notNow')}
            </Button>
            <Show when={!phone()}>
              <Text size="sm" tone="muted">
                {t('shell-task.vendorDown.note')}
              </Text>
            </Show>
          </Wrap>
        </Stack>
      </Banner>
    );
  }
}
