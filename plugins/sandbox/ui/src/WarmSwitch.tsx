// Settings → Computers → Sandboxes → Start faster (ADR-0202): `sandbox.makeAhead`, off by default (D-0023). On, New
// task makes a sandbox while you type a task with Sandbox picked, so Send starts it at once.
import type { JSX } from 'solid-js';
import { computed, entityKey, setSetting, type PeerId, type PluginClient, type SettingRow } from '@wisp/client';
import { SettingsGroup, SwitchSetting, type SettingSource } from '@wisp/ui';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

/** The switch (the host's `api::MAKE_AHEAD_SETTING`). */
export const MAKE_AHEAD = 'sandbox.makeAhead';

export function WarmSwitch(props: { readonly client: PluginClient }): JSX.Element {
  const c = props.client;
  const setting = c.entities.row<SettingRow>('setting', entityKey(c.home, MAKE_AHEAD));
  const source: SettingSource<boolean> = {
    key: MAKE_AHEAD,
    value: computed(() => setting()?.value === true),
    lockedBy: computed(() => setting()?.locked_by ?? undefined),
    set: (v) => void c.run(setSetting, { peer: c.home as PeerId, key: MAKE_AHEAD, value: v }).catch(() => undefined),
  };
  return (
    <SettingsGroup part="sandbox.warm" title={t('sandbox.warm')}>
      <SwitchSetting part="sandbox.makeAhead" title={t('sandbox.warm.switch')} description={t('sandbox.warm.hint')} source={source} locked={(by) => t('sandbox.own.locked', { by })} />
    </SettingsGroup>
  );
}
