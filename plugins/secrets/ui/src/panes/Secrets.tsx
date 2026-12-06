// Settings → Secrets (ADR-0182, mock B): the switch (off by default), each vault as a card with how it connects
// (1Password: its desktop app, or a service-account token for a box with no app) and where it stands, then every
// secret wisp knows by name: stored here, a vault reference read when a process starts, or given to a task that
// asked. Nothing here ever shows a value: the list has names and references only.

import { For, Show, createResource, createSignal, onCleanup, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { Box, Button, Card, Grid, Icon, Inline, Input, Link, Menu, Pill, SettingsGroup, SettingsNote, SettingsRow, Skeleton, Stack, SwitchSetting, Tabs, Text, useSignal, type SettingSource } from '@wisp/ui';
import { computed, entityKey, setSetting } from '@wisp/client';
import { removeSecret, secretsList, secretsStatus, setRef, setToken } from '../commands.ts';
import { t } from '../i18n.ts';
import { fromRow } from '../source.ts';
import { ENABLED, type Entry, type ProviderStatus } from '../types.ts';
import '../i18n/lazy.ts';

const TONE = { ok: 'good', locked: 'warn', waiting: 'warn', missing: 'bad', failing: 'bad', off: 'neutral', '': 'neutral' } as const;

/** `secrets.enabled` is a bool setting: anything but `true` is off. `done` runs once the server has it (the status read
 *  before then still said "off": the switch shows at once, the cards follow the server). */
function enabled(c: PluginClient, done: () => void): SettingSource<boolean> {
  const s = fromRow(c, ENABLED, false);
  return {
    value: computed(() => (s.value as () => unknown)() === true),
    ...(s.lockedBy && { lockedBy: s.lockedBy }),
    set: (on) => void c.run(setSetting, { peer: c.home, key: ENABLED, value: on }).then(done, () => {}),
  };
}

function OnePassword(props: { readonly client: PluginClient; readonly p: ProviderStatus; readonly refresh: () => void; readonly testing: boolean }): JSX.Element {
  const c = props.client;
  const [how, setHow] = createSignal(props.p.how === 'service' ? 'service' : 'desktop');
  const [token, setTok] = createSignal('');
  const [busy, setBusy] = createSignal(false);
  const save = (value: string | undefined): void => {
    setBusy(true);
    void c
      .run(setToken, { peer: c.home, provider: props.p.id, ...(value !== undefined && { token: value }) })
      .then(() => setTok(''))
      .catch(() => {})
      .finally(() => {
        setBusy(false);
        props.refresh();
      });
  };
  const line = (): string => {
    const p = props.p;
    if (p.state === 'ok') return p.account ? t('secrets.op.signedIn', { account: p.account }) : t('secrets.op.ready');
    if (p.state === 'off') return t('secrets.op.off');
    // what to do, in wisp's words; `op`'s own message (a service account's refusal, a missing field) otherwise
    if (p.state === 'locked' && !p.hasToken) return t('secrets.op.locked');
    if (p.state === 'waiting') return t('secrets.op.waiting');
    return p.message ?? '';
  };
  return (
    <Card part="secrets.provider" {...((props.p.state === 'missing' || props.p.state === 'failing') && { tone: 'bad' as const })} pad="5">
      <Stack gap="3">
        <Inline gap="2" align="center">
          <Icon name="lock" size="sm" />
          <Box grow>
            <Text weight="semibold">{props.p.label}</Text>
          </Box>
          <Pill tone={TONE[props.p.state]} dot size="sm">
            {t(`secrets.state.${props.p.state || 'off'}` as never)}
          </Pill>
        </Inline>
        <Show when={props.p.state !== 'missing'}>
          <Tabs
            part="secrets.provider.how"
            variant="seg"
            aria-label={t('secrets.op.how')}
            value={how()}
            onChange={setHow}
            items={[
              { value: 'desktop', label: t('secrets.op.desktop') },
              { value: 'service', label: t('secrets.op.service') },
            ]}
          />
        </Show>
        <Text size="sm" tone={props.p.state === 'missing' || props.p.state === 'failing' ? 'bad' : 'muted'}>
          {line()}
        </Text>
        <Show when={how() === 'service' && props.p.state !== 'missing'}>
          <Show
            when={!props.p.hasToken}
            fallback={
              <Inline gap="2">
                <Text size="sm" tone="muted">
                  {t('secrets.op.tokenSaved')}
                </Text>
              </Inline>
            }
          >
            <Inline gap="2">
              <Box grow>
                <Input type="password" size="sm" aria-label={t('secrets.op.token')} placeholder={t('secrets.op.tokenHint')} value={token()} onInput={setTok} autocomplete="off" />
              </Box>
              <Button size="sm" variant="primary" disabled={token().trim() === ''} loading={busy()} onClick={() => save(token().trim())}>
                {t('secrets.op.saveToken')}
              </Button>
            </Inline>
          </Show>
        </Show>
        <Inline gap="2" align="center">
          <Button part="secrets.provider.test" size="sm" variant="secondary" loading={props.testing} onClick={() => props.refresh()}>
            {t('secrets.op.test')}
          </Button>
          {/* installed it? Test checks again */}
          <Show when={props.p.state === 'missing'}>
            <Link href={props.p.installUrl ?? 'https://developer.1password.com/docs/cli/get-started/'} external>
              {t('secrets.op.install')}
            </Link>
          </Show>
          <Show when={props.p.hasToken}>
            <Button part="secrets.provider.disconnect" size="sm" variant="ghost" loading={busy()} onClick={() => save(undefined)}>
              {t('secrets.op.disconnect')}
            </Button>
          </Show>
        </Inline>
      </Stack>
    </Card>
  );
}

/** The task a secret was given to, by its title when this client has its row (else its id), followed live. */
function GivenTo(props: { readonly client: PluginClient; readonly id: string }): JSX.Element {
  const row = useSignal(props.client.entities.row<{ title?: string; summary?: { title?: string } }>('session', entityKey(props.client.home, props.id)));
  return <>{t('secrets.list.task', { task: row()?.title ?? row()?.summary?.title ?? props.id })}</>;
}

/** What a secret is, in words: its reference, where it's kept, or the task it was given to. */
function EntryLine(props: { readonly client: PluginClient; readonly e: Entry }): JSX.Element {
  return (
    <Show when={props.e.kind === 'task'} fallback={props.e.kind === 'reference' ? (props.e.reference ?? '') : t('secrets.list.stored')}>
      <GivenTo client={props.client} id={props.e.taskId ?? ''} />
    </Show>
  );
}

function AddRef(props: { readonly client: PluginClient; readonly done: () => void }): JSX.Element {
  const c = props.client;
  const [name, setName] = createSignal('');
  const [ref, setR] = createSignal('');
  const [busy, setBusy] = createSignal(false);
  const ok = (): boolean => /^[A-Za-z_][A-Za-z0-9_]*$/.test(name().trim()) && ref().trim().startsWith('op://');
  const add = (): void => {
    setBusy(true);
    void c
      .run(setRef, { peer: c.home, name: name().trim(), reference: ref().trim() })
      .then(() => {
        setName('');
        setR('');
        props.done();
      })
      .catch(() => {})
      .finally(() => setBusy(false));
  };
  return (
    <SettingsRow
      part="secrets.add"
      title={t('secrets.add.title')}
      description={t('secrets.add.description')}
      wideControl
      control={
        <Inline gap="2">
          <Input size="sm" mono aria-label={t('secrets.add.name')} placeholder={t('secrets.add.namePlaceholder')} value={name()} onInput={setName} />
          <Input size="sm" mono aria-label={t('secrets.add.reference')} placeholder={t('secrets.add.refPlaceholder')} value={ref()} onInput={setR} />
          <Button size="sm" variant="secondary" disabled={!ok()} loading={busy()} onClick={add}>
            {t('secrets.add.button')}
          </Button>
        </Inline>
      }
    />
  );
}

export default function Secrets(props: { readonly client: PluginClient }): JSX.Element {
  const c = props.client;
  const scope = c.scope.child('secrets-pane');
  onCleanup(() => scope.dispose());
  const [status, { refetch }] = createResource(() => c.run(secretsStatus, { peer: c.home }).catch(() => undefined));
  const [list, { refetch: reload }] = createResource(() => c.run(secretsList, { peer: c.home }).catch(() => [] as Entry[]));
  const on = enabled(c, () => (void refetch(), void reload()));
  const isOn = useSignal(on.value as () => boolean);
  const forget = (e: Entry): void => void c.run(removeSecret, { peer: c.home, name: e.name, ...(e.taskId && { taskId: e.taskId }) }).then(() => void reload(), () => {});
  return (
    <>
      <SettingsGroup part="secrets.switch">
        <SwitchSetting part="secrets.enabled" title={t('secrets.enabled.title')} description={t('secrets.enabled.description')} source={on} locked={(by) => t('secrets.locked', { by })} />
      </SettingsGroup>
      <Show when={isOn()}>
        <Grid min="picker-side" gap="4" align="stretch" part="secrets.providers">
          <Show when={status()} fallback={<Skeleton shape="block" label={t("secrets.loading")} />}>
            {(s) => <For each={s().providers}>{(p) => <OnePassword client={c} p={p} refresh={() => void refetch()} testing={status.loading} />}</For>}
          </Show>
          <Card part="secrets.more" pad="5">
            <Stack gap="2">
              <Inline gap="2" align="center">
                <Icon name="plus" size="sm" />
                <Text weight="semibold" tone="muted">
                  {t('secrets.more.title')}
                </Text>
              </Inline>
              <Text size="sm" tone="muted">
                {t('secrets.more.description')}
              </Text>
            </Stack>
          </Card>
        </Grid>
        <SettingsGroup part="secrets.list" title={t('secrets.list.title')} description={t('secrets.list.description')}>
          <For each={list() ?? []} fallback={<SettingsRow title={t('secrets.list.empty')} />}>
            {(e) => (
              <SettingsRow
                part="secrets.entry"
                icon={e.kind === 'task' ? 'agent' : e.kind === 'reference' ? 'external' : 'lock'}
                title={e.name}
                description={<Text size="sm" mono={e.kind === 'reference'} tone="muted" truncate><EntryLine client={c} e={e} /></Text>}
                control={<Menu trigger={{ icon: 'dots', 'aria-label': t('secrets.list.actions'), variant: 'ghost', size: 'xs' }} items={[{ value: 'remove', label: t('secrets.list.remove'), icon: 'trash' }]} onSelect={() => forget(e)} placement="bottom-end" />}
              />
            )}
          </For>
          <AddRef client={c} done={() => void reload()} />
        </SettingsGroup>
        <SettingsNote part="secrets.note">{t('secrets.note')}</SettingsNote>
      </Show>
    </>
  );
}
