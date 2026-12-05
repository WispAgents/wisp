// Settings → General, in the tasks group (`shell.settings:tasks`): Follow GitHub Actions runs, the switch for `ship.runs`
// (ADR-0174; off by default, D-0023). On, an agent's `wisp_run` and a pasted run link attach runs to the task, the
// Runs card shows them, and the task wakes when one it waits on ends.
import type { JSX } from 'solid-js';
import { computed, entityKey, setSetting, type SettingRow } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { SwitchSetting, type SettingSource } from '@wisp/ui';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

export const RUNS = 'ship.runs';

export default function RunsRow(props: ExtensionProps): JSX.Element {
  const row = props.client.entities.row<SettingRow>('setting', entityKey(props.client.home, RUNS));
  const source: SettingSource<boolean> = {
    value: computed(() => row()?.value === true), // unset: off (its declared default)
    lockedBy: computed(() => row()?.locked_by ?? undefined),
    set: (on) => void props.client.run(setSetting, { peer: props.client.home, key: RUNS, value: on }).catch(() => undefined),
  };
  return (
    <SwitchSetting
      part="ship.settings.runs"
      title={t('wisp.ship.settings.runs')}
      description={t('wisp.ship.settings.runs.hint')}
      source={source}
      locked={(by) => t('wisp.ship.settings.locked', { by })}
    />
  );
}
