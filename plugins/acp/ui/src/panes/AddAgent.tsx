// Settings → Agents → Add an agent (ADR-0158, mock B picked 2026-12-02): the switch (off by default, D-0023), then ACP's
// registry as rows, each with what it runs on and its one action (Add, Open, Get it), searchable, and an agent that
// isn't in it by its command line. Adding opens the new agent's own detail, where its Test is already running.
import { createMemo, createResource, createSignal, For, Show, type JSX } from 'solid-js';
import { entityKey, setSetting, type SettingRow } from '@wisp/client';
import { useShell, type ExtensionProps } from '@wisp/shell';
import { Button, Inline, Input, Link, Pill, SettingsGroup, SettingsNote, SettingsRow, Switch, Text, useSignal } from '@wisp/ui';
import { addAgent, registry } from '../commands.ts';
import { ago, entryState, shownEntries } from '../lib.ts';
import { SETTING, type RegistryEntry, type RegistryView } from '../types.ts';
import { t } from '../i18n.ts';
import '../i18n/lazy.ts';

const quiet = (p: Promise<unknown>): void => {
  p.catch(() => {}); // the shell's onError shows the rollback toast
};

export default function AddAgent(props: ExtensionProps): JSX.Element {
  const c = props.client;
  const peer = c.home;
  const shell = useShell();
  const setting = useSignal(c.entities.row<SettingRow>('setting', entityKey(peer, SETTING)));
  const on = (): boolean => {
    const v = setting()?.value;
    return v === true || v === 'on';
  };
  const [fresh, setFresh] = createSignal(false);
  // read once it's on; Refresh asks the server to fetch it again (the day's copy otherwise)
  const [view, { refetch }] = createResource(
    () => (on() ? { fresh: fresh() } : false),
    (a): Promise<RegistryView> => c.run(registry, { peer, ...(a.fresh && { fresh: true }) }).catch((e: unknown) => ({ entries: [], fetchedAt: 0, error: String((e as { message?: unknown })?.message ?? e) })),
  );
  const refresh = (): void => {
    if (fresh()) void refetch();
    else setFresh(true);
  };
  const [query, setQuery] = createSignal('');
  const entries = createMemo(() => shownEntries(view.latest?.entries ?? [], query()));
  // the Add pressed (its id): its button says Adding… until the answer
  const [adding, setAdding] = createSignal('');
  const [line, setLine] = createSignal('');
  const [lineError, setLineError] = createSignal('');
  const open = (id: string): void =>
    c.navigate({ t: 'openOverlay', overlay: { kind: 'viewer', id: 'shell-settings.sheet' as never, params: { pane: 'agents', filter: id } } });
  const add = (key: string, args: { registry: string } | { command: string }): void => {
    setAdding(key);
    c.run(addAgent, { peer, ...args })
      .then((row) => {
        shell.toast.show(t('acp.add.added', { name: row.name }), { tone: 'success', description: t('acp.add.addedHint') });
        if ('command' in args) setLine('');
        open(row.id);
      })
      .catch((e: unknown) => {
        if ('command' in args) setLineError(String((e as { message?: unknown })?.message ?? e));
      })
      .finally(() => setAdding(''));
  };
  const addLine = (): void => {
    const l = line().trim();
    setLineError(l === '' ? t('acp.line.needed') : '');
    if (l !== '') add('line', { command: l });
  };
  const fetched = (): string => {
    const at = view.latest?.fetchedAt ?? 0;
    if (!at) return '';
    const a = ago(at, Date.now());
    return a.unit === 'now' ? t('acp.registry.fetchedNow') : t(`acp.registry.fetched.${a.unit}`, { n: a.n });
  };

  const Entry = (p: { readonly e: RegistryEntry }): JSX.Element => {
    const s = (): ReturnType<typeof entryState> => entryState(p.e);
    const busy = (): boolean => adding() === p.e.id;
    return (
      <SettingsRow
        part="acp.registry.entry"
        title={p.e.name}
        description={p.e.description}
        keepRight
        control={
          <Inline gap="3">
            <Show when={s().kind === 'added'}>
              <Pill tone="good" dot variant="plain" part="acp.registry.added">
                {t('acp.registry.added')}
              </Pill>
              <Button size="sm" part="acp.registry.open" onClick={() => open((s() as { harness: string }).harness)}>
                {t('acp.registry.open')}
              </Button>
            </Show>
            <Show when={s().kind === 'runs' || s().kind === 'here'}>
              <Text size="sm" tone="muted" nowrap>
                {s().kind === 'here' ? t('acp.registry.here') : t('acp.registry.runsWith', { via: (s() as { via: string }).via })}
              </Text>
              <Button size="sm" part="acp.registry.add" disabled={adding() !== ''} onClick={() => add(p.e.id, { registry: p.e.id })}>
                {busy() ? t('acp.add.adding') : t('acp.addButton')}
              </Button>
            </Show>
            <Show when={s().kind === 'missing'}>
              <Pill tone="bad" dot variant="plain" part="acp.registry.missing" title={t(`acp.registry.missingHint.${(s() as { via: 'npx' | 'uvx' | 'binary' }).via}`)}>
                {t('acp.registry.missing')}
              </Pill>
              <Show when={p.e.website}>
                <Link href={p.e.website} external part="acp.registry.get">
                  {t('acp.registry.get')}
                </Link>
              </Show>
            </Show>
          </Inline>
        }
      />
    );
  };

  return (
    <>
      <SettingsGroup part="acp.add">
        <SettingsRow
          part="acp.switch"
          settingKey={SETTING}
          title={t('acp.add.title')}
          description={t('acp.add.lede')}
          control={<Switch aria-label={t('acp.add.switch')} checked={on()} onChange={(v) => quiet(c.run(setSetting, { peer, key: SETTING, value: v }))} />}
        />
      </SettingsGroup>
      <Show when={on()}>
        <SettingsGroup
          part="acp.registry"
          title={t('acp.registry.title')}
          actions={
            <Button size="sm" variant="ghost" icon="replay" part="acp.registry.refresh" disabled={view.loading} onClick={refresh}>
              {view.loading ? t('acp.registry.refreshing') : t('acp.registry.refresh')}
            </Button>
          }
        >
          <SettingsRow
            part="acp.registry.search"
            title={t('acp.registry.searchTitle')}
            wideControl
            control={
              <Input
                type="search"
                size="sm"
                icon="search"
                aria-label={t('acp.registry.search', { count: view.latest?.entries.length ?? 0 })}
                placeholder={t('acp.registry.search', { count: view.latest?.entries.length ?? 0 })}
                value={query()}
                onInput={setQuery}
              />
            }
          />
          <Show when={view.latest} fallback={<SettingsNote part="acp.registry.loading" boxed>{t('acp.registry.loading')}</SettingsNote>}>
            <For each={entries()} fallback={<SettingsNote part="acp.registry.none" boxed>{t('acp.registry.none', { query: query() })}</SettingsNote>}>
              {(e) => <Entry e={e} />}
            </For>
          </Show>
        </SettingsGroup>
        <Show when={view.latest?.error}>
          {(err) => (
            <SettingsNote part="acp.registry.error" after={10}>
              <Text size="sm" tone="bad">
                {t('acp.registry.error', { error: err() })}
              </Text>
            </SettingsNote>
          )}
        </Show>
        <SettingsGroup part="acp.line" title={t('acp.line.title')}>
          <SettingsRow
            part="acp.line.row"
            title={t('acp.line.label')}
            description={
              <Show when={lineError()} fallback={t('acp.line.hint')}>
                <Text size="sm" tone="bad">
                  {lineError()}
                </Text>
              </Show>
            }
            wideControl
            control={
              <Inline gap="2">
                <Input
                  size="sm"
                  mono
                  aria-label={t('acp.line.label')}
                  placeholder={t('acp.line.example')}
                  value={line()}
                  onInput={(v) => {
                    setLine(v);
                    setLineError('');
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') addLine();
                  }}
                />
                <Button size="sm" part="acp.line.add" disabled={adding() !== ''} onClick={addLine}>
                  {adding() === 'line' ? t('acp.add.adding') : t('acp.addButton')}
                </Button>
              </Inline>
            }
          />
        </SettingsGroup>
        <SettingsNote part="acp.note" after={10} inset>
          {[fetched(), t('acp.note.permissions')].filter(Boolean).join(' ')}
        </SettingsNote>
      </Show>
    </>
  );
}
