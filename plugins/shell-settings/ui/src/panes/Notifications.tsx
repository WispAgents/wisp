// Settings → Notifications (v1 'notifications'). The switch is wisp's own on/off preference; the
// permission (the browser's, the desktop app's, the phone app's) can only be granted from here, never revoked, so when
// it blocks the switch it shows as the row's hint (v1 notify.js). Turning it on asks for the permission first.

import { createMemo, createSignal, onCleanup, type JSX } from 'solid-js';
import { computed, type PluginClient, type Settings } from '@wisp/client';
import { projectList, useShell, type Permission } from '@wisp/shell';
import { Button, Code, SelectSetting, SettingsGroup, SettingsRow, Switch, SwitchSetting, useSignal, type SettingSource } from '@wisp/ui';
import { lastUsed, projectItems } from '../channel-project.ts';
import { t } from '../i18n.ts';
import { fromRow, onOff, text } from '../source.ts';
import { KEYS, VIEW_ID } from '../types.ts';
import '../i18n/lazy.ts';

/** v1 paint(): the hint under the switch. A phone's block is undone in its Settings, not a browser's site settings. The
 *  iPhone app says when its notes come (IOS-06): iOS suspends the app's page about 3 s after it leaves the screen,
 *  whatever background time the app holds, and it has no push yet: so only while wisp is open (IOS-15); never more than
 *  it does. */
export function notifyHint(perm: Permission, on: boolean, phone = false, onlyOpen = false): string {
  if (perm === 'denied') return t(phone ? 'shell-settings.notify.blockedPhone' : 'shell-settings.notify.blocked');
  if (perm === 'unsupported') return t('shell-settings.notify.unsupported');
  const state = t(on ? 'shell-settings.notify.on' : 'shell-settings.notify.off');
  return onlyOpen ? `${state} · ${t('shell-settings.notify.iphone')}` : state;
}

/** The phone apps' own notifications switch (packages/shell settings-decls `shell.notify.phone`, a device key). */
export const PHONE_NOTIFY = 'shell.notify.phone';

export function phoneSwitch(settings: Pick<Settings, 'get' | 'set'>): SettingSource<boolean> {
  const v = settings.get(PHONE_NOTIFY);
  return { value: computed(() => v() !== false), set: (on) => void settings.set(PHONE_NOTIFY, on).catch(() => undefined) };
}

/** The permission is the platform's (`notifyPermission`/`requestNotify`): the browser's Notification API, the desktop
 * app's (its init.js backs it), or the phone app's LocalNotifications plugin. The phone's WebView has no Notification
 * API, so reading `globalThis.Notification` here kept its switch disabled at *Not supported here*. */
function Desktop(props: { readonly client: PluginClient }): JSX.Element {
  const shell = useShell();
  const platform = shell.platform;
  // a phone's switch is its own (a device setting, on by default): the computer's is its desktop's, off until turned
  // on there, and the phone notifier used to read it, so no phone ever posted a note
  const src = platform.phone ? phoneSwitch(shell.client.settings) : onOff(fromRow(props.client, KEYS.notify), false);
  const on = useSignal(src.value);
  // 'prompt' until the platform answers (a phone asks its native side): the switch shows, off, never a flash of blocked
  const [perm, setPerm] = createSignal<Permission>('prompt');
  const read = (): void => void platform.notifyPermission().then(setPerm, () => setPerm('unsupported'));
  read();
  // allowed (or blocked) in the phone's or browser's settings meanwhile: read again on the way back
  const back = (): void => {
    if (document.visibilityState === 'visible') read();
  };
  document.addEventListener('visibilitychange', back);
  onCleanup(() => document.removeEventListener('visibilitychange', back));
  const toggle = async (want: boolean): Promise<void> => {
    if (want && perm() !== 'granted') {
      const asked = await platform.requestNotify().catch(() => 'denied' as const);
      setPerm(asked);
      if (asked !== 'granted') return;
    }
    src.set(want);
  };
  return (
    <SettingsRow
      part="settings.notify"
      settingKey={KEYS.notify}
      title={t(platform.phone ? 'shell-settings.notify.phone' : 'shell-settings.notify')}
      description={notifyHint(perm(), on() && perm() === 'granted', platform.phone, platform.notifyOnlyOpen === true)}
      control={<Switch checked={on() && perm() === 'granted'} disabled={perm() === 'denied' || perm() === 'unsupported'} onChange={(v) => void toggle(v)} aria-label={t(platform.phone ? 'shell-settings.notify.phone' : 'shell-settings.notify')} />}
    />
  );
}

/** v1 Phone → Telegram's Default project, for every channel: Last used (named), or one project. */
function ChannelProject(props: { readonly client: PluginClient }): JSX.Element {
  const projectRows = useSignal(props.client.entities.list<unknown>('project'));
  const sessionRows = useSignal(props.client.entities.list<unknown>('session'));
  const projects = createMemo(() => projectList(projectRows(), undefined));
  const items = createMemo(() => projectItems(projects(), lastUsed(projects(), sessionRows()), (name) => (name ? t('shell-settings.channelProject.lastOf', { name }) : t('shell-settings.channelProject.last'))));
  return (
    <SelectSetting
      part="settings.channelProject"
      title={t('shell-settings.channelProject')}
      description={t('shell-settings.channelProject.hint')}
      source={text(fromRow(props.client, KEYS.channelProject), '')}
      locked={(by) => t('shell-settings.locked', { by })}
      items={items()}
    />
  );
}

export default function Notifications(props: { readonly client: PluginClient }): JSX.Element {
  // v1's Set up opened the Phone dialog: wisp.channels' Settings → Phone pane
  const openPhone = (): void => props.client.navigate({ t: 'openOverlay', overlay: { kind: 'sheet', id: VIEW_ID, params: { pane: 'phone' } } });
  return (
    <>
      <SettingsGroup part="settings.notifications.here">
        <Desktop client={props.client} />
      </SettingsGroup>
      <SettingsGroup part="settings.notifications.away">
        <SettingsRow
          title={t('shell-settings.phone')}
          description={t('shell-settings.phone.hint')}
          control={
            <Button size="sm" variant="ghost" onClick={openPhone}>
              {t('shell-settings.phone.setup')}
            </Button>
          }
        />
        <SwitchSetting
          part="settings.acceptChannels"
          title={t('shell-settings.channels')}
          description={
            <>
              {t('shell-settings.channels.hint.pre')}
              <Code>{t('shell-settings.channels.hint.code')}</Code>
              {t('shell-settings.channels.hint.post')}
            </>
          }
          source={onOff(fromRow(props.client, KEYS.acceptChannels), false, KEYS.acceptChannels)}
          locked={(by) => t('shell-settings.locked', { by })}
        />
        <ChannelProject client={props.client} />
      </SettingsGroup>
    </>
  );
}
