// Settings → General, in the tasks group (`shell.settings:tasks`): Design mode, the switch for `terminal.design`
// (ADR-0182; on by default since 2026-12-08, the owner's call).
import { computed, setSetting } from '@wisp/client';
import type { JSX } from 'solid-js';
import type { ExtensionProps } from '@wisp/shell/contract';
import { SwitchSetting, type SettingSource } from '@wisp/ui';
import { DESIGN_SETTING, settingRow } from './setting.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

export default function SettingRow(props: ExtensionProps): JSX.Element {
  const row = settingRow(props.client);
  const source: SettingSource<boolean> = {
    value: computed(() => row()?.value !== false), // unset: on (its declared default)
    lockedBy: computed(() => row()?.locked_by ?? undefined),
    set: (on) => void props.client.run(setSetting, { peer: props.client.home, key: DESIGN_SETTING, value: on }).catch(() => undefined),
  };
  return <SwitchSetting part="design.settings" title={t('design.setting')} description={t('design.setting.hint')} source={source} locked={(by) => t('design.setting.locked', { by })} />;
}
