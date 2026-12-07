// Settings → General, in the tasks group (`shell.settings:tasks`): Live guest links, the switch for `share.guestLinks`
// (ADR-0181; off by default, D-0023). On, a task's ⋯ menu offers Share with guest…, which needs wisp Grid.
import type { JSX } from 'solid-js';
import { computed, entityKey, setSetting, type SettingRow } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { SwitchSetting, type SettingSource } from '@wisp/ui';
import { SWITCH } from './model.ts';
import '../i18n/lazy.ts';

export default function GuestSwitch(props: ExtensionProps): JSX.Element {
  const c = props.client;
  const row = c.entities.row<SettingRow>('setting', entityKey(c.home, SWITCH));
  const source: SettingSource<boolean> = {
    value: computed(() => row()?.value === true), // unset: off (its declared default)
    lockedBy: computed(() => row()?.locked_by ?? undefined),
    set: (on) => void c.run(setSetting, { peer: c.home, key: SWITCH, value: on }).catch(() => undefined),
  };
  return (
    <SwitchSetting
      part="guest.settings"
      title={c.t('stuff.guest.setting')}
      description={c.t('stuff.guest.settingHint')}
      source={source}
      locked={(by) => c.t('stuff.guest.locked', { by })}
    />
  );
}
