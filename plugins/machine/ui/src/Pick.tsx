// Free up space's other groups (ADR-0219 option B): what another plugin adds through `machine.reclaim@1` with rows to
// tick (wisp.caches' tool caches), drawn here so that plugin needs no UI of its own. Tick, then one Free runs the group's
// command with the ticked ids; what freeing them costs later sits beside the button. A group behind a setting shows its
// switch, and off it's that alone.

import { entityKey, setSetting, type PluginClient, type SettingRow } from '@wisp/client';
import { Button, Checkbox, Each, Inline, Section, Switch, Text, UsageList, UsageRow, UsageSkeleton, useSignal } from '@wisp/ui';
import { Show, createMemo, createSignal, type JSX } from 'solid-js';
import { pickFree } from './commands.ts';
import type { MachineData } from './data.ts';
import type { Host } from './host.ts';
import type { PickGroup, PickItem } from './types.ts';
import { isPick, pickTotal, size } from './view.ts';
import './i18n/lazy.ts';

interface Props {
  readonly client: PluginClient;
  readonly host: Host;
  readonly data: MachineData;
}

/** Other plugins' groups (`machine.reclaim@1`), in the order they came. */
export function PickGroups(props: Props): JSX.Element {
  const groups = createMemo(() => (props.data.snap()?.reclaim ?? []).filter(isPick));
  return (
    <Each items={groups()} key={(g) => g.kind}>
      {(g) => <PickSection {...props} group={g()} />}
    </Each>
  );
}

/** The group's switch answers at once from its setting row (patched by the write); the rows follow on the next tick. */
function useOn(props: Props & { readonly group: PickGroup }): () => boolean {
  const setting = useSignal(props.client.entities.row<SettingRow>('setting', entityKey(props.data.peer, props.group.setting ?? '')));
  return () => {
    const v = setting()?.value;
    return v === undefined ? props.group.on : v === true || v === 'on';
  };
}

function PickSection(props: Props & { readonly group: PickGroup }): JSX.Element {
  const t = props.client.t;
  const g = (): PickGroup => props.group;
  const peer = props.data.peer;
  const on = useOn(props);
  const [ticked, setTicked] = createSignal<ReadonlySet<string>>(new Set());
  const [freeing, setFreeing] = createSignal(false);
  // a ticked row that went, or whose tool started, is no longer counted
  const picked = createMemo(() => g().items.filter((i) => ticked().has(i.id) && !i.busy));
  const tick = (id: string, v: boolean): void => {
    setTicked((s): ReadonlySet<string> => (v ? new Set([...s, id]) : new Set([...s].filter((x) => x !== id))));
  };
  const free = async (): Promise<void> => {
    const ids = picked().map((i) => i.id);
    if (!ids.length) return;
    setFreeing(true);
    try {
      const r = await props.client.run(pickFree(peer, g().command), { ids });
      props.host.toast.success(t('machine.pick.freed', { size: size(r.freed) }));
      for (const [id, why] of r.kept) props.host.toast.show(t('machine.pick.kept', { name: g().items.find((i) => i.id === id)?.label ?? id, why }), { tone: 'info' });
      setTicked(new Set<string>());
    } catch {
      // refused: the runner's toast says why
    } finally {
      setFreeing(false);
    }
  };
  const toggle = (v: boolean): void => void props.client.run(setSetting, { peer, key: g().setting ?? '', value: v }).catch(() => {});
  return (
    <Section
      title={g().title}
      description={on() && g().on && !g().measuring ? t('machine.pick.desc', { size: size(pickTotal(g())) }) : g().note}
      part="machine.pick"
      actions={
        <Show when={g().setting}>
          <Switch aria-label={t('machine.pick.switch', { name: g().title })} checked={on()} onChange={toggle} />
        </Show>
      }
    >
      <Show when={on()}>
        <Show when={g().on && !g().measuring} fallback={<UsageSkeleton cols={1} />}>
          <Show when={g().items.length} fallback={<Text tone="muted" size="sm">{t('machine.pick.none')}</Text>}>
            <Text as="p" tone="muted" size="xs">
              {g().note}
            </Text>
            <UsageList>
              <Each items={g().items} key={(i) => i.id}>
                {(i) => <PickRow t={t} item={i()} ticked={ticked().has(i().id)} freeing={freeing()} onTick={(v) => tick(i().id, v)} />}
              </Each>
            </UsageList>
            <FreeBar t={t} picked={picked()} freeing={freeing()} onFree={() => void free()} />
          </Show>
        </Show>
      </Show>
    </Section>
  );
}

type T = PluginClient['t'];

function PickRow(props: { readonly t: T; readonly item: PickItem; readonly ticked: boolean; readonly freeing: boolean; readonly onTick: (v: boolean) => void }): JSX.Element {
  const i = (): PickItem => props.item;
  return (
    <UsageRow
      busy={props.freeing && props.ticked}
      title={i().label}
      sub={i().busy ? props.t('machine.pick.busy', { why: i().busy ?? '' }) : i().detail}
      cells={[{ label: props.t('machine.col.folder'), value: size(i().bytes) }]}
      part="machine.pick.row"
      actions={
        <Checkbox aria-label={props.t('machine.pick.tick', { name: i().label })} checked={props.ticked && !i().busy} disabled={!!i().busy || props.freeing} onChange={props.onTick} />
      }
    />
  );
}

/** What freeing the ticked rows costs later, and the one button that frees them. */
function FreeBar(props: { readonly t: T; readonly picked: readonly PickItem[]; readonly freeing: boolean; readonly onFree: () => void }): JSX.Element {
  const costs = (): string => [...new Set(props.picked.map((i) => i.cost).filter((c): c is string => !!c))].join('; ');
  const bytes = (): number => props.picked.reduce((n, i) => n + i.bytes, 0);
  return (
    <Inline gap="3" align="center" justify="between">
      <Text tone="muted" size="xs">
        {props.picked.length ? costs() : props.t('machine.pick.hint')}
      </Text>
      <Button variant="secondary" size="sm" part="machine.pick.free" disabled={!props.picked.length} loading={props.freeing} onClick={props.onFree}>
        {props.picked.length ? props.t('machine.pick.free', { size: size(bytes()) }) : props.t('machine.pick.freeNone')}
      </Button>
    </Inline>
  );
}
