// Whether Vendor down's card could show (ADR-0168): Settings → Vendor down is on and one harness has MIN_TASKS rows
// stuck. Cheap and in the plugin's first code, so the card's own (its chips, its tiles, their CSS) loads only then and
// never with the first screen; the card itself applies the time window.
import { createRoot, type Accessor } from 'solid-js';
import { computed, entityKey, type PluginClient, type SettingRow } from '@wisp/client';
import { useSignal } from '@wisp/ui/pure';

export const MIN_TASKS = 3;
const SETTING = 'runtime.vendorDown';

interface StuckRow {
  readonly agent?: unknown;
  readonly archived?: unknown;
  readonly parent_id?: unknown;
  readonly summary?: { readonly stuck?: unknown };
}

/** Counts stuck rows per harness: any with MIN_TASKS or more. */
export function anyDown(rows: readonly StuckRow[]): boolean {
  const n = new Map<string, number>();
  for (const r of rows) {
    if (!r.summary?.stuck || r.archived || r.parent_id || typeof r.agent !== 'string') continue;
    const k = (n.get(r.agent) ?? 0) + 1;
    if (k >= MIN_TASKS) return true;
    n.set(r.agent, k);
  }
  return false;
}

// one per client for the app's life: the slots ask on every change, and a client is made once
const gates = new WeakMap<PluginClient, Accessor<boolean>>();
export function mayShow(c: PluginClient): boolean {
  let g = gates.get(c);
  if (!g) {
    g = createRoot(() => {
      const setting = c.entities.row<SettingRow>('setting', entityKey(c.home, SETTING));
      const rows = c.entities.list<StuckRow>('session');
      return useSignal(computed(() => (setting()?.value === true || setting()?.value === 'on') && anyDown(rows() as readonly StuckRow[])));
    });
    gates.set(c, g);
  }
  return g();
}
