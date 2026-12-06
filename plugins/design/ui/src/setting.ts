// The switch (D-0023: off by default): wisp.terminal's `terminal.design`, on this computer's wisp. Off, there's no
// Design button, shortcut or card, and the agent's `wisp_preview` says it's off.
import { computed, entityKey, type PluginClient, type Readable, type SettingRow } from '@wisp/client';

export const DESIGN_SETTING = 'terminal.design';

export function settingRow(client: PluginClient) {
  return client.entities.row<SettingRow>('setting', entityKey(client.home, DESIGN_SETTING));
}

/** Design mode is on (unset: off, its declared default). */
export const designOn = (client: PluginClient): Readable<boolean> => {
  const row = settingRow(client);
  return computed(() => row()?.value === true);
};
