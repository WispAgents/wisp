// Settings → Sandboxes → Destinations (ADR-0192 §7, mock A of design/mockups/sandbox-destinations.html): the switch for
// `sandbox.byoc` first (off by default, D-0023: Settings' search and the server's "turn it on" both send people here),
// then, while it's on, one row per place sandboxes can run, as Connectors' rows are (its mark, its name and a Default
// chip, its provider, where, and how many run of its most), Set up on one not set up yet, and ⋯ for Set up again,
// Refresh image, Test, Make default and Remove…; the wisp Grid's row while this computer is signed in to one that makes
// sandboxes; + Add opens Add destination. Make default and Remove show at once; whatever a command answers shows on its
// row (Testing…, Ready: …, why it failed), never only in a toast.
import { Show, createEffect, createResource, createSignal, on, type JSX } from 'solid-js';
import { computed, entityKey, setSetting, type PeerId, type PluginClient, type SettingRow } from '@wisp/client';
import { Button, Checkbox, Dialog, ForKeyed, Inline, Menu, Pill, SettingsGroup, SettingsRow, Stack, SwitchSetting, Text, useSignal, type MenuEntry, type SettingSource } from '@wisp/ui';
import { AddDestination } from './AddDestination.tsx';
import { destList, destRefresh, destRemove, destSetup, destTest, setDefault, type DestList, type DestView } from './dest-commands.ts';
import { GRID, markOf, placeOf, stateOf } from './dest-model.ts';
import { errorText } from './model.ts';
import { forget } from './pick.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

/** The switch everything here sits behind (the host's `api::BYOC_SETTING`). */
export const BYOC = 'sandbox.byoc';

type Busy = 'setup' | 'refresh' | 'test';
/** What a row says under it after its last command: Ready, Not ready, or why it failed. */
type Note = { readonly tone: 'good' | 'warn' | 'bad'; readonly text: string };

export function Destinations(props: {
  readonly client: PluginClient;
  /** this computer is signed in to a grid that makes sandboxes: its row shows */
  readonly gridOn: boolean;
  /** a destination came, went or changed: the pane's own list asks again */
  readonly onChange: () => void;
}): JSX.Element {
  const c = props.client;
  const peer = c.home as PeerId;
  const setting = c.entities.row<SettingRow>('setting', entityKey(c.home, BYOC));
  const source: SettingSource<boolean> = {
    key: BYOC,
    value: computed(() => setting()?.value === true),
    lockedBy: computed(() => setting()?.locked_by ?? undefined),
    // the switch moves at once (the setting's optimistic patch), so the list it asks for can reach the server before
    // the setting does and come back `on: false`: asked again once the server has it (the latest ask's answer wins)
    set: (v) =>
      void c.run(setSetting, { peer, key: BYOC, value: v }).then(
        () => (v ? void refetch() : undefined),
        () => undefined,
      ),
  };
  const byoc = useSignal(source.value);
  // asked only while the switch is on; a list that couldn't be had shows no rows (the server answers `on: false` while
  // it's off), never an error here
  const [data, { mutate, refetch }] = createResource(
    () => byoc() || undefined,
    () => c.run(destList, { peer }).catch((): DestList | undefined => undefined),
  );
  const [busy, setBusy] = createSignal<Readonly<Record<string, Busy>>>({});
  const [notes, setNotes] = createSignal<Readonly<Record<string, Note>>>({});
  const [adding, setAdding] = createSignal(false);
  const [removing, setRemoving] = createSignal<DestView | undefined>(undefined);
  const [teardown, setTeardown] = createSignal(false);
  const list = (): readonly DestView[] => data()?.destinations ?? [];
  const def = (): string | null | undefined => data()?.default;

  const note = (name: string, n: Note | undefined): void =>
    void setNotes(({ [name]: _, ...rest }) => (n ? { ...rest, [name]: n } : rest));
  const work = (name: string, b: Busy | undefined): void =>
    void setBusy(({ [name]: _, ...rest }) => (b ? { ...rest, [name]: b } : rest));
  // switched: New task's Sandbox pick asks again the next time it's drawn
  createEffect(on(byoc, () => forget(), { defer: true }));
  const changed = (l?: DestList): void => {
    if (l) mutate(l);
    else void refetch();
    // New task's Sandbox pick asks again the next time it's drawn
    forget();
    props.onChange();
  };
  const failed = (name: string, what: Busy) => (e: unknown): void => {
    work(name, undefined);
    // "Couldn't set up", never "set up again" (the menu's words, for one that was): one that was is said the same
    const label = what === 'setup' ? t('sandbox.dest.setup') : t(`sandbox.dest.menu.${what}`);
    note(name, { tone: 'bad', text: `${t('sandbox.dest.failed', { what: label.toLowerCase() })}: ${errorText(e)}` });
  };

  const run = (d: DestView, b: Busy): void => {
    work(d.name, b);
    note(d.name, undefined);
    if (b === 'test') {
      void c.run(destTest, { peer, name: d.name }).then((r) => {
        work(d.name, undefined);
        const message = r.status.note ? `${r.status.message} ${r.status.note}` : r.status.message;
        note(d.name, { tone: r.status.ready ? 'good' : 'warn', text: t(r.status.ready ? 'sandbox.dest.ready' : 'sandbox.dest.notReady', { message }) });
      }, failed(d.name, b));
      return;
    }
    void c.run(b === 'setup' ? destSetup : destRefresh, { peer, name: d.name }).then((s) => {
      work(d.name, undefined);
      const bad = s.steps.find((x) => x.state === 'failed');
      if (bad) note(d.name, { tone: 'bad', text: `${bad.label}: ${bad.detail ?? ''}`.trim() });
      changed();
    }, failed(d.name, b));
  };

  // the Default chip moves at once; refused, it goes back, with why on the row
  const makeDefault = (name: string): void => {
    const was = data();
    if (was) mutate({ ...was, default: name || null, destinations: was.destinations.map((x) => ({ ...x, default: x.name === name })) });
    void c.run(setDefault, { peer, name }).then(changed, (e: unknown) => {
      if (was) mutate(was);
      note(name || GRID, { tone: 'bad', text: errorText(e) });
    });
  };

  // Remove: asked first (what goes with it); the row goes at once, and comes back with why when it's refused
  const remove = (d: DestView): void => {
    const was = data();
    if (was) mutate({ ...was, destinations: was.destinations.filter((x) => x.name !== d.name) });
    void c.run(destRemove, { peer, name: d.name, force: d.active > 0, teardown: teardown() }).then(changed, (e: unknown) => {
      if (was) mutate(was);
      note(d.name, { tone: 'bad', text: errorText(e) });
    });
  };

  const menu = (d: DestView): MenuEntry[] => {
    const unset = stateOf(d).kind !== 'ready';
    return [
      { value: 'setup', label: t(unset ? 'sandbox.dest.setup' : 'sandbox.dest.menu.setup'), icon: 'wizard', disabled: d.missing },
      { value: 'refresh', label: t('sandbox.dest.menu.refresh'), icon: 'rotate', disabled: unset },
      { value: 'test', label: t('sandbox.dest.menu.test'), icon: 'check', disabled: d.missing },
      d.default ? { value: 'undefault', label: t('sandbox.dest.menu.undefault'), icon: 'star' } : { value: 'default', label: t('sandbox.dest.menu.default'), icon: 'star', disabled: unset },
      { kind: 'separator' },
      { value: 'remove', label: t('sandbox.dest.menu.remove'), icon: 'trash', danger: true },
    ];
  };
  const act = (d: DestView, v: string): void => {
    if (v === 'setup' || v === 'refresh' || v === 'test') run(d, v);
    else if (v === 'default') makeDefault(d.name);
    else if (v === 'undefault') makeDefault('');
    else if (v === 'remove') {
      setTeardown(false);
      setRemoving(d);
    }
  };

  const describe = (d: DestView): string => {
    const s = stateOf(d);
    const b = busy()[d.name];
    if (b) return t(`sandbox.dest.busy.${b}`);
    const state = s.kind === 'missing' ? t('sandbox.dest.missing') : s.kind === 'unset' ? t('sandbox.dest.unset') : t('sandbox.dest.running', { active: s.active, max: s.max });
    return [d.label, placeOf(d), state].filter(Boolean).join(' · ');
  };
  const below = (name: string): JSX.Element | undefined => {
    const n = notes()[name];
    return n ? (
      <Text as="p" size="sm" tone={n.tone} part="sandbox.dest.note">
        {n.text}
      </Text>
    ) : undefined;
  };
  const chip = (): JSX.Element => (
    <Pill size="sm" tone="accent" part="sandbox.dest.default">
      {t('sandbox.dest.default')}
    </Pill>
  );

  const shown = (): boolean => byoc() && data()?.on === true;
  return (
    <>
      <SettingsGroup
        part="sandbox.dest"
        title={t('sandbox.dest')}
        description={t('sandbox.dest.hint')}
        actions={
          <Show when={shown()}>
            <Button size="sm" variant="ghost" icon="plus" part="sandbox.dest.add" onClick={() => setAdding(true)}>
              {t('sandbox.dest.add')}
            </Button>
          </Show>
        }
      >
        <SwitchSetting
          part="sandbox.byoc"
          title={t('sandbox.own')}
          description={t('sandbox.own.hint')}
          source={source}
          locked={(by) => t('sandbox.own.locked', { by })}
        />
        <Show when={shown()}>
        <Show when={props.gridOn}>
          <SettingsRow
            part="sandbox.dest.grid"
            tile={markOf(GRID)}
            title={t('sandbox.pick.grid')}
            description={
              <Inline gap="2">
                <Show when={def() === GRID}>{chip()}</Show>
              </Inline>
            }
            control={
              <Show when={def() !== GRID}>
                <Menu
                  part="sandbox.dest.menu"
                  trigger={{ icon: 'dots', 'aria-label': t('sandbox.dest.menu', { name: t('sandbox.pick.grid') }), variant: 'ghost', size: 'sm' }}
                  items={[{ value: 'default', label: t('sandbox.dest.menu.default'), icon: 'star' }]}
                  onSelect={() => makeDefault(GRID)}
                />
              </Show>
            }
            below={below(GRID)}
          />
        </Show>
        <ForKeyed each={list()} by={(d) => d.name}>
          {(d) => (
            <SettingsRow
              part="sandbox.dest.row"
              tile={markOf(d().provider)}
              title={d().name}
              description={
                <Inline gap="2">
                  <Show when={d().default}>{chip()}</Show>
                  <Text tone={stateOf(d()).kind === 'ready' || busy()[d().name] ? 'muted' : 'bad'} truncate>
                    {describe(d())}
                  </Text>
                </Inline>
              }
              control={
                <Inline gap="2">
                  <Show when={stateOf(d()).kind === 'unset'}>
                    <Button size="sm" variant="secondary" loading={busy()[d().name] === 'setup'} onClick={() => run(d(), 'setup')} part="sandbox.dest.setup">
                      {t('sandbox.dest.setup')}
                    </Button>
                  </Show>
                  <Menu
                    part="sandbox.dest.menu"
                    trigger={{ icon: 'dots', 'aria-label': t('sandbox.dest.menu', { name: d().name }), variant: 'ghost', size: 'sm' }}
                    items={menu(d())}
                    onSelect={(v) => act(d(), v)}
                  />
                </Inline>
              }
              below={below(d().name)}
            />
          )}
        </ForKeyed>
        <Show when={list().length === 0}>
          <SettingsRow
            part="sandbox.dest.empty"
            tile="plus"
            title={t('sandbox.dest.add')}
            description={t('sandbox.dest.add.hint')}
            control={
              <Button size="sm" variant="secondary" onClick={() => setAdding(true)} part="sandbox.dest.empty.add">
                {t('sandbox.dest.add.go')}
              </Button>
            }
          />
        </Show>
        </Show>
      </SettingsGroup>
      <Show when={adding()}>
        <AddDestination client={c} taken={list().map((d) => d.name)} onClose={() => setAdding(false)} onSaved={() => changed()} />
      </Show>
      <Show when={removing()}>
        {(d) => (
          <Dialog
            open
            role="alertdialog"
            size="sm"
            part="sandbox.dest.confirm"
            title={t('sandbox.dest.remove.title', { name: d().name })}
            onOpenChange={(o) => {
              if (!o) setRemoving(undefined);
            }}
            footer={
              <Inline gap="3" justify="end">
                <Button variant="ghost" onClick={() => setRemoving(undefined)}>
                  {t('sandbox.confirm.cancel')}
                </Button>
                <Button
                  variant="danger"
                  part="sandbox.dest.confirm.ok"
                  onClick={() => {
                    const x = d();
                    setRemoving(undefined);
                    remove(x);
                  }}
                >
                  {t('sandbox.dest.remove.ok')}
                </Button>
              </Inline>
            }
          >
            <Stack gap="3">
              <Text as="p">{t('sandbox.dest.remove.body')}</Text>
              <Show when={d().active > 0}>
                <Text as="p" tone="bad">
                  {t('sandbox.dest.remove.running', { count: d().active })}
                </Text>
              </Show>
              <Show when={!d().missing && stateOf(d()).kind === 'ready'}>
                <Checkbox checked={teardown()} onChange={setTeardown} label={t('sandbox.dest.remove.teardown')} part="sandbox.dest.confirm.teardown" />
              </Show>
            </Stack>
          </Dialog>
        )}
      </Show>
    </>
  );
}
