// Settings → General, in the tasks group (`shell.settings:tasks`), under Design mode: Devices, the switch for
// `devices.on` (ADR-0188; off by default, D-0023). Until now only All settings had it, by its key.
import { computed, entityKey, setSetting, type SettingRow } from '@wisp/client';
import type { JSX } from 'solid-js';
import type { ExtensionProps } from '@wisp/shell/contract';
import { SwitchSetting, type SettingSource } from '@wisp/ui';
import { DEVICES_SETTING } from './device-setting.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

export default function DevicesSettingRow(props: ExtensionProps): JSX.Element {
  const row = props.client.entities.row<SettingRow>('setting', entityKey(props.client.home, DEVICES_SETTING));
  const source: SettingSource<boolean> = {
    value: computed(() => row()?.value === true),
    lockedBy: computed(() => row()?.locked_by ?? undefined),
    set: (on) => void props.client.run(setSetting, { peer: props.client.home, key: DEVICES_SETTING, value: on }).catch(() => undefined),
  };
  return <SwitchSetting part="design.devices.settings" title={t('design.devices.setting')} description={t('design.devices.setting.hint')} source={source} locked={(by) => t('design.setting.locked', { by })} />;
}
