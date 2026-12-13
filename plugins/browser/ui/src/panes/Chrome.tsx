// Settings → Chrome (ADR-0191): the switch (`browser.enabled`, off by default), how to add the extension, the requests
// waiting (Allow / Deny, as the task list's card), and each paired browser with its last use and Remove.
import { createSignal, For, onCleanup, Show, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { useShell } from '@wisp/shell';
import { Button, englishT, Inline, SettingsGroup, SettingsRow, SwitchSetting, timeLabel, useSignal, type SettingSource } from '@wisp/ui';
import { t } from '../i18n.ts';
import '../i18n/lazy.ts';
import { fromRow } from '../source.ts';
import { allow, asking, deny, enabledSwitch, KIND, paired, revoke, SETTING, TOPIC, type PairRow } from '../types.ts';

/** wisp for Chrome's listing (chrome.yml keeps it at the latest release, ADR-0193). */
const STORE = 'https://chromewebstore.google.com/detail/wisp-for-chrome/pnminmohebafbidjhichmlomijbphckd';

export default function Chrome(props: { readonly client: PluginClient }): JSX.Element {
  const c = props.client;
  const shell = useShell();
  const peer = c.home;
  const scope = c.scope.child('browser-pane');
  onCleanup(() => scope.dispose());
  c.watch(peer, TOPIC, scope);
  const rows = useSignal(c.entities.list<PairRow>(KIND));
  const on: SettingSource<boolean> = enabledSwitch(fromRow(c, SETTING, false));
  const enabled = useSignal(on.value);
  const [now, setNow] = createSignal(scope.timers.now());
  scope.interval(30_000, () => setNow(scope.timers.now()));
  const [busy, setBusy] = createSignal<string>();
  const act = (cmd: typeof allow | typeof deny | typeof revoke, id: string): void => {
    setBusy(id);
    void c
      .run(cmd as typeof allow, { peer, id })
      .catch(() => undefined)
      .finally(() => setBusy(undefined));
  };
  const when = (at: number): string => timeLabel(at, now(), englishT);
  const list = (): readonly PairRow[] => rows() as readonly PairRow[];
  return (
    <>
      <SettingsGroup part="browser.home">
        <SwitchSetting part="settings.browser" title={t('browser.on.title')} description={t('browser.on.description')} source={on} />
        <Show when={enabled()}>
          <SettingsRow
            part="browser.install"
            title={t('browser.install.title')}
            description={t('browser.install.description')}
            control={
              <Button size="sm" variant="ghost" icon="external" part="browser.install.open" onClick={() => shell.platform.openExternal(STORE)}>
                {t('browser.install.open')}
              </Button>
            }
          />
        </Show>
      </SettingsGroup>
      <Show when={asking(list(), now()).length > 0}>
        <SettingsGroup part="browser.asking">
          <For each={asking(list(), now())}>
            {(r) => (
              <SettingsRow
                part="browser.asking.row"
                icon="web"
                title={t('browser.ask.title', { name: r.name })}
                description={t('browser.ask.body', { code: r.code })}
                control={
                  <Inline gap="1">
                    <Button size="sm" variant="primary" loading={busy() === r.id} onClick={() => act(allow, r.id)}>
                      {t('browser.ask.allow')}
                    </Button>
                    <Button size="sm" variant="ghost" disabled={busy() === r.id} onClick={() => act(deny, r.id)}>
                      {t('browser.ask.deny')}
                    </Button>
                  </Inline>
                }
              />
            )}
          </For>
        </SettingsGroup>
      </Show>
      <SettingsGroup part="browser.paired" title={t('browser.paired')}>
        <Show when={paired(list()).length > 0} fallback={<SettingsRow part="browser.paired.none" title="" description={t('browser.paired.none')} control={<span />} />}>
          <For each={paired(list())}>
            {(r) => (
              <SettingsRow
                part="browser.paired.row"
                icon="web"
                title={r.name}
                description={r.state === 'allowed' ? t('browser.ask.waiting') : r.last_used > 0 ? t('browser.paired.used', { when: when(r.last_used) }) : t('browser.paired.never')}
                control={
                  <Button size="sm" variant="ghost" tone="bad" loading={busy() === r.id} title={t('browser.removeTitle', { name: r.name })} onClick={() => act(revoke, r.id)}>
                    {t('browser.remove')}
                  </Button>
                }
              />
            )}
          </For>
        </Show>
      </SettingsGroup>
    </>
  );
}
