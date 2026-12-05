// Settings → General's Phone app row (ADR-0169), in `shell.settings:general`: where you stand with the phone apps and
// Get it (the same dialog as Home's card), then the switch that suggests them on Home (`grid-client.phoneApp`,
// declared by wisp.grid-client, off by default). Read from Settings → Cloud's row and the home wisp's `setting` row:
// the switch flips at once and a refusal rolls back with the client's toast.
import { Show, type JSX } from 'solid-js';
import { computed, entityKey, setSetting, type SettingRow } from '@wisp/client';
import { viewIntent } from '@wisp/shell';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Button, Pill, SettingsGroup, SettingsRow, SwitchSetting, Wrap, type SettingSource } from '@wisp/ui';
import { t } from '../i18n.ts';
import { asked, PHONE_ON_HOME, phoneOf, VIEW_PHONE } from '../phone.ts';
import { useCloud } from './state.ts';
import '../i18n/lazy.ts';

export const openPhoneApp = (c: ExtensionProps['client']): void => c.navigate(viewIntent({ kind: VIEW_PHONE, slot: 'overlay', overlay: 'dialog' }, null));

export default function PhoneRow(props: ExtensionProps): JSX.Element {
  const { c, r } = useCloud(props.client);
  const p = () => phoneOf(r());
  const setting = c.entities.row<SettingRow>('setting', entityKey(c.home, PHONE_ON_HOME));
  const onHome: SettingSource<boolean> = {
    value: computed(() => setting()?.value === true), // unset: off (its declared default)
    lockedBy: computed(() => setting()?.locked_by ?? undefined),
    set: (on) => void c.run(setSetting, { peer: c.home, key: PHONE_ON_HOME, value: on }).catch(() => undefined),
  };
  return (
    <SettingsGroup part="grid-client.phoneApp.settings">
      <SettingsRow
        part="grid-client.phoneApp.row"
        icon="phone"
        title={t('grid-client.phoneApp.row')}
        description={asked(p()) ? t('grid-client.phoneApp.rowAsked', { email: p().email }) : t('grid-client.phoneApp.rowAsk')}
        control={
          <Wrap gap="2" justify="end">
            <Show when={p().android === 'added'}>
              <Pill tone="good" icon="check">
                {t('grid-client.phoneApp.androidIn')}
              </Pill>
            </Show>
            <Show when={p().android === 'requested'}>
              <Pill tone="accent">{t('grid-client.phoneApp.androidRequested')}</Pill>
            </Show>
            <Show when={p().ios}>
              <Pill tone="accent">{t('grid-client.phoneApp.iosIn')}</Pill>
            </Show>
            <Show when={!(p().ios && p().android === 'added')}>
              <Button size="sm" onClick={() => openPhoneApp(c)}>
                {t('grid-client.phoneApp.rowGo')}
              </Button>
            </Show>
          </Wrap>
        }
        keepRight
      />
      <SwitchSetting
        part="grid-client.phoneApp.onHome"
        title={t('grid-client.phoneApp.onHome')}
        description={t('grid-client.phoneApp.onHomeHint')}
        source={onHome}
        locked={(by) => t('grid-client.phoneApp.locked', { by })}
      />
    </SettingsGroup>
  );
}
