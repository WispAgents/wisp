// wisp.browser's rows and commands as the UI reads them (ADR-0191): one row per browser paired or asking, on TOPIC from
// the home peer (never a key).
import { computed, defineCommand, type Json, type PeerId } from '@wisp/client';
import type { SettingSource } from '@wisp/ui';
import type { Topic } from '@wisp/protocol';

export const TOPIC = 'plugin:wisp.browser:pairs' as Topic;
export const KIND = 'browser.pair';
export const SETTING = 'browser.enabled';

export type PairState = 'pending' | 'allowed' | 'paired' | 'denied';

export interface PairRow {
  readonly id: string;
  readonly name: string;
  readonly origin: string;
  readonly state: PairState;
  readonly code: string;
  readonly created_at: number;
  readonly last_used: number;
}

/** A request waits this long for Allow (wisp-browser-core PENDING_MS). */
export const PENDING_MS = 10 * 60 * 1000;

/** The requests to show Allow / Deny for, oldest first. */
export function asking(rows: readonly PairRow[], now: number): PairRow[] {
  return rows.filter((r) => r.state === 'pending' && now - r.created_at < PENDING_MS).sort((a, b) => a.created_at - b.created_at);
}

/** The browsers that may start tasks (or are collecting their key), newest use first. */
export function paired(rows: readonly PairRow[]): PairRow[] {
  return rows.filter((r) => r.state === 'paired' || r.state === 'allowed').sort((a, b) => b.last_used - a.last_used || b.created_at - a.created_at);
}

export const allow = defineCommand<{ peer: PeerId; id: string }, PairRow>({ id: 'browser.allow', owner: (a) => a.peer, wire: (a) => ({ id: a.id }), optimistic: 'none', pending: 'Allow' });
export const deny = defineCommand<{ peer: PeerId; id: string }, Record<string, never>>({ id: 'browser.deny', owner: (a) => a.peer, wire: (a) => ({ id: a.id }), optimistic: 'none', pending: 'Deny' });
export const revoke = defineCommand<{ peer: PeerId; id: string }, Record<string, never>>({ id: 'browser.revoke', owner: (a) => a.peer, wire: (a) => ({ id: a.id }), optimistic: 'none', pending: 'Remove' });

/** The switch over `browser.enabled`. It's declared `bool`, so settings.set refuses the 'on' / 'off' a v1 switch writes
 * ("browser.enabled must be true or false") and the switch snapped back: this one writes true / false. Reads either. */
export function enabledSwitch(s: SettingSource<Json>): SettingSource<boolean> {
  return {
    value: computed(() => {
      const v = (s.value as () => Json)();
      return v === true || v === 'on';
    }),
    ...(s.lockedBy && { lockedBy: s.lockedBy }),
    set: (on) => s.set(on),
  };
}
