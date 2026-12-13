// Settings → Secrets (ADR-0190; the owner's pick, mock C of design/mockups/secrets-rework.html, 2026-12-13): what
// secrets are for in one line, the switch (off by default: agents' requests and 1Password), then two steps. 1, where
// values live: this computer (always ready), each vault (1Password: install, test, desktop app or service-account
// token) and another vault (a plugin: the Plugins pane's Cast box, filled in). 2, your secrets by name, with one *Add
// secret* (a typed value or a 1Password field). wisp's own keys in secrets.json (connectors' sign-ins, machines' keys)
// fold into one read-only row: they're managed where they're used. Nothing here ever shows a value.

import { For, Show, createResource, createSignal, onCleanup, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { Button, Inline, Input, Link, Menu, Pill, SettingsGroup, SettingsNote, SettingsRow, Skeleton, SwitchSetting, Tabs, Text, Wrap, useSignal, type SettingSource } from '@wisp/ui';
import { computed, entityKey, setSetting } from '@wisp/client';
import { added } from '../changed.ts';
import { removeSecret, secretsList, secretsStatus, setToken } from '../commands.ts';
import { t } from '../i18n.ts';
import { wispKeys } from '../pure.ts';
import { fromRow } from '../source.ts';
import { ENABLED, type Entry, type ProviderStatus } from '../types.ts';
import { VIEW } from '../views.ts';
import '../i18n/lazy.ts';

const TONE = { ok: 'good', locked: 'warn', waiting: 'warn', missing: 'bad', failing: 'bad', off: 'neutral', '': 'neutral' } as const;

/** `secrets.enabled` is a bool setting: anything but `true` is off. `done` runs once the server has it (the status read
 *  before then still said "off": the switch shows at once, the rows follow the server). */
function enabled(c: PluginClient, done: () => void): SettingSource<boolean> {
  const s = fromRow(c, ENABLED, false);
  return {
    value: computed(() => (s.value as () => unknown)() === true),
    ...(s.lockedBy && { lockedBy: s.lockedBy }),
    set: (on) => void c.run(setSetting, { peer: c.home, key: ENABLED, value: on }).then(done, () => {}),
  };
}

/** A vault's row (1Password): what it needs or who's signed in, in one line, Test and Install; once it's installed and
 *  on, how it connects (desktop app or a service-account token) under it. */
function Vault(props: { readonly client: PluginClient; readonly p: ProviderStatus; readonly refresh: () => void; readonly testing: boolean }): JSX.Element {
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
    if (p.state === 'missing') return t('secrets.op.missing');
    // what to do, in wisp's words; `op`'s own message (a service account's refusal, a missing field) otherwise
    if (p.state === 'locked' && !p.hasToken) return t('secrets.op.locked');
    if (p.state === 'waiting') return t('secrets.op.waiting');
    return p.message ?? '';
  };
  const connects = (): boolean => props.p.state !== 'missing' && props.p.state !== 'off';
  return (
    <SettingsRow
      part="secrets.provider"
      tile="lock"
      title={props.p.label}
      description={
        <Text size="sm" tone={props.p.state === 'failing' ? 'bad' : 'muted'}>
          {line()}
        </Text>
      }
      keepRight
      control={
        <Inline gap="2" align="center">
          <Show when={props.p.state !== 'missing' && props.p.state !== 'off'}>
            <Pill tone={TONE[props.p.state]} dot size="sm">
              {t(`secrets.state.${props.p.state || 'off'}` as never)}
            </Pill>
          </Show>
          <Show when={props.p.state !== 'off'}>
            <Button part="secrets.provider.test" size="sm" variant="secondary" loading={props.testing} onClick={() => props.refresh()}>
              {t('secrets.op.test')}
            </Button>
          </Show>
          {/* installed it? Test checks again */}
          <Show when={props.p.state === 'missing'}>
            <Link part="secrets.provider.install" href={props.p.installUrl ?? 'https://developer.1password.com/docs/cli/get-started/'} external>
              {t('secrets.op.install')}
            </Link>
          </Show>
        </Inline>
      }
      {...(connects() && {
        below: (
          <Wrap gap="2" align="center">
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
            <Show when={how() === 'service'}>
              <Show
                when={!props.p.hasToken}
                fallback={
                  <Text size="sm" tone="muted">
                    {t('secrets.op.tokenSaved')}
                  </Text>
                }
              >
                <Input type="password" size="sm" aria-label={t('secrets.op.token')} placeholder={t('secrets.op.tokenHint')} value={token()} onInput={setTok} autocomplete="off" />
                <Button size="sm" variant="primary" disabled={token().trim() === ''} loading={busy()} onClick={() => save(token().trim())}>
                  {t('secrets.op.saveToken')}
                </Button>
              </Show>
            </Show>
            <Show when={props.p.hasToken}>
              <Button part="secrets.provider.disconnect" size="sm" variant="ghost" loading={busy()} onClick={() => save(undefined)}>
                {t('secrets.op.disconnect')}
              </Button>
            </Show>
          </Wrap>
        ),
      })}
    />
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

/** *Kept by wisp*: the connectors and machines whose keys wisp keeps, in one line; Show lists the names, read-only. */
function KeptByWisp(props: { readonly names: readonly string[] }): JSX.Element {
  const [open, setOpen] = createSignal(false);
  const what = (): string => {
    const k = wispKeys(props.names);
    const parts = [
      ...(k.connectors.length > 0 ? [t('secrets.wisp.signIns', { names: k.connectors.length > 1 ? t('secrets.wisp.and', { first: k.connectors.slice(0, -1).join(', '), last: k.connectors.at(-1) ?? '' }) : (k.connectors[0] ?? '') })] : []),
      ...(k.machines > 0 ? [t('secrets.wisp.machines', { count: k.machines })] : []),
      ...(k.other > 0 ? [t('secrets.wisp.other', { count: k.other })] : []),
    ];
    return parts.join(', ');
  };
  return (
    <SettingsGroup part="secrets.wisp">
      <SettingsRow
        part="secrets.wisp.row"
        tile="settings"
        title={t('secrets.wisp.title')}
        description={
          <Text size="sm" tone="muted" truncate>
            {t('secrets.wisp.description', { what: what() })}
          </Text>
        }
        control={
          <Button part="secrets.wisp.show" size="sm" variant="ghost" onClick={() => setOpen((o) => !o)}>
            {open() ? t('secrets.wisp.hide') : t('secrets.wisp.show', { count: props.names.length })}
          </Button>
        }
      />
      <Show when={open()}>
        <For each={props.names}>
          {(n) => <SettingsRow part="secrets.wisp.entry" title={n} description={<Text size="sm" tone="muted">{t('secrets.wisp.readOnly')}</Text>} />}
        </For>
      </Show>
    </SettingsGroup>
  );
}

export default function Secrets(props: { readonly client: PluginClient }): JSX.Element {
  const c = props.client;
  const scope = c.scope.child('secrets-pane');
  onCleanup(() => scope.dispose());
  const [status, { refetch }] = createResource(() => c.run(secretsStatus, { peer: c.home }).catch(() => undefined));
  // read again when the Add secret dialog (an overlay of its own) keeps one
  const [list, { refetch: reload }] = createResource(added, () => c.run(secretsList, { peer: c.home }).catch(() => [] as Entry[]));
  const on = enabled(c, () => (void refetch(), void reload()));
  const isOn = useSignal(on.value as () => boolean);
  const mine = (): Entry[] => (list() ?? []).filter((e) => e.kind !== 'wisp');
  const wisps = (): string[] => (list() ?? []).filter((e) => e.kind === 'wisp').map((e) => e.name);
  const asked = (): number => mine().filter((e) => e.kind === 'task').length;
  const forget = (e: Entry): void => void c.run(removeSecret, { peer: c.home, name: e.name, ...(e.taskId && { taskId: e.taskId }) }).then(() => void reload(), () => {});
  const opReady = (): boolean => isOn() && (status()?.providers ?? []).some((p) => p.state === 'ok');
  const addSecret = (): void => c.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: VIEW.add as never, params: { peer: c.home, op: opReady() } } });
  // another vault is a plugin on `secrets.provider@1`: Plugins' Cast box, the change already described
  const anotherVault = (): void =>
    c.navigate({ t: 'openOverlay', overlay: { kind: 'viewer', id: 'shell-settings.sheet' as never, params: { pane: 'plugins', filter: t('secrets.vault.cast') } } });
  return (
    <>
      <SettingsGroup part="secrets.intro">
        <SettingsRow part="secrets.intro.row" title={t('secrets.intro.title')} description={t('secrets.intro.body')} />
      </SettingsGroup>
      <SettingsGroup part="secrets.switch">
        <SwitchSetting part="secrets.enabled" title={t('secrets.enabled.title')} description={t('secrets.enabled.description')} source={on} locked={(by) => t('secrets.locked', { by })} />
      </SettingsGroup>
      <SettingsGroup part="secrets.where" step={{ n: 1, done: true }} title={t('secrets.where.title')} description={t('secrets.where.description')}>
        <SettingsRow
          part="secrets.here"
          tile="laptop"
          title={t('secrets.here.title')}
          description={t('secrets.here.description')}
          control={
            <Pill tone="good" dot size="sm">
              {t('secrets.state.ok')}
            </Pill>
          }
        />
        <Show when={status()} fallback={<SettingsRow part="secrets.provider" tile="lock" title={t('secrets.op.name')} description={<Skeleton shape="line" label={t('secrets.loading')} />} />}>
          {(s) => <For each={s().providers}>{(p) => <Vault client={c} p={isOn() ? p : { ...p, state: 'off' }} refresh={() => void refetch()} testing={status.loading} />}</For>}
        </Show>
        <SettingsRow
          part="secrets.more"
          tile="plus"
          title={t('secrets.more.title')}
          description={t('secrets.more.description')}
          control={
            <Button part="secrets.more.make" size="sm" variant="secondary" onClick={anotherVault}>
              {t('secrets.more.make')}
            </Button>
          }
        />
      </SettingsGroup>
      <SettingsGroup
        part="secrets.list"
        step={{ n: 2, done: mine().length > 0 }}
        title={t('secrets.list.title')}
        description={mine().length === 0 ? t('secrets.list.description') : asked() === 0 ? t('secrets.list.count', { count: mine().length }) : t('secrets.list.given', { saved: t('secrets.list.count', { count: mine().length }), asked: asked() })}
        actions={
          <Button part="secrets.add" size="sm" variant="secondary" icon="plus" onClick={addSecret}>
            {t('secrets.add.open')}
          </Button>
        }
      >
        <For each={mine()} fallback={<SettingsNote boxed>{t('secrets.list.empty')}</SettingsNote>}>
          {(e) => (
            <SettingsRow
              part="secrets.entry"
              tile={e.kind === 'task' ? 'agent' : e.kind === 'reference' ? 'external' : 'lock'}
              title={e.name}
              description={
                <Text size="sm" mono={e.kind === 'reference'} tone="muted" truncate>
                  <EntryLine client={c} e={e} />
                </Text>
              }
              control={<Menu trigger={{ icon: 'dots', 'aria-label': t('secrets.list.actions'), variant: 'ghost', size: 'xs' }} items={[{ value: 'remove', label: t('secrets.list.remove'), icon: 'trash' }]} onSelect={() => forget(e)} placement="bottom-end" />}
            />
          )}
        </For>
      </SettingsGroup>
      <Show when={wisps().length > 0}>
        <KeptByWisp names={wisps()} />
      </Show>
    </>
  );
}
