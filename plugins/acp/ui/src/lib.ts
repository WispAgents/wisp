// What Add an agent and an ACP agent's detail say, pure so tests read it (ADR-0158 §4–5).

import type { DeepReadonly } from '@wisp/client';
import type { AgentRow, AuthMethod, RegistryEntry, TestResult } from './types.ts';

/** A registry row's state and its one action: Open (added), Add (it can run here), Get it (its program isn't here). */
export type EntryState =
  | { readonly kind: 'added'; readonly harness: string }
  | { readonly kind: 'runs'; readonly via: 'npx' | 'uvx' }
  | { readonly kind: 'here' }
  | { readonly kind: 'missing'; readonly via: RegistryEntry['via'] };

export function entryState(e: RegistryEntry): EntryState {
  if (e.added) return { kind: 'added', harness: e.added };
  if (!e.found) return { kind: 'missing', via: e.via };
  return e.via === 'binary' ? { kind: 'here' } : { kind: 'runs', via: e.via };
}

/** The registry narrowed by `query` (every word in its name, id or description), the ones that run here first, then by
 *  name; the server's order otherwise kept. */
export function shownEntries(entries: readonly RegistryEntry[], query: string): RegistryEntry[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const hit = (e: RegistryEntry): boolean => {
    const text = `${e.name} ${e.id} ${e.description}`.toLowerCase();
    return words.every((w) => text.includes(w));
  };
  const rank = (e: RegistryEntry): number => (e.added ? 0 : e.found ? 1 : 2);
  return entries.filter(hit).sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
}

/** What the last Test found, as its detail's words take it. */
export type TestSays =
  | { readonly kind: 'never' }
  | { readonly kind: 'testing' }
  | { readonly kind: 'failed'; readonly error: string }
  | { readonly kind: 'signedOut'; readonly who: string; readonly how: string }
  | { readonly kind: 'ok'; readonly who: string };

export function testSays(row: Pick<AgentRow, 'name' | 'testing'> & { readonly test?: DeepReadonly<TestResult> | undefined }): TestSays {
  if (row.testing) return { kind: 'testing' };
  const r = row.test;
  if (!r) return { kind: 'never' };
  const who = [r.agent || row.name, r.version].filter(Boolean).join(' ');
  if (!r.ok) return { kind: 'failed', error: r.error ?? '' };
  if (r.signedOut) return { kind: 'signedOut', who, how: (r.auth ?? []).join(', ') };
  return { kind: 'ok', who };
}

/** What it can do, from the last good Test: the keys of the pills to show. */
export function caps(r: DeepReadonly<TestResult> | undefined): ('resume' | 'mcp' | 'images')[] {
  if (!r?.ok) return [];
  return (['resume', 'mcp', 'images'] as const).filter((k) => r[k]);
}

/** An env var name as wisp takes it: letters, digits and `_`, not starting with a digit. */
export function envKeyOk(key: string): boolean {
  return /^[A-Za-z_][A-Za-z0-9_]*$/.test(key);
}

/** Whether `key` looks like a secret (a key, a token, a password): the Add box turns Secret on for it. */
export function looksSecret(key: string): boolean {
  return /(KEY|TOKEN|SECRET|PASSWORD|PASS|AUTH|CREDENTIAL)/i.test(key);
}

/** How long ago `at` was, in the largest unit (s, min, h, d): for "Last test: 2 min ago". */
export function ago(at: number, now: number): { readonly n: number; readonly unit: 'now' | 'min' | 'h' | 'd' } {
  const s = Math.max(0, Math.round((now - at) / 1000));
  if (s < 60) return { n: 0, unit: 'now' };
  if (s < 3600) return { n: Math.floor(s / 60), unit: 'min' };
  if (s < 86_400) return { n: Math.floor(s / 3600), unit: 'h' };
  return { n: Math.floor(s / 86_400), unit: 'd' };
}

/** Whether its sign-in shows (ADR-0164): the last Test found it signed out, or a sign-in is going or just failed. */
export function wantsSignIn(row: { readonly test?: DeepReadonly<TestResult> | undefined; readonly signing?: DeepReadonly<AgentRow['signing']> | null }): boolean {
  // the table writes a cleared one as null
  return row.test?.signedOut === true || row.signing != null;
}

/** The ways it signs in, the ones wisp does all by itself first (its own sign-in page, its login), keys last; the
 *  server's order otherwise kept. */
export function signInMethods(test: DeepReadonly<TestResult> | undefined): DeepReadonly<AuthMethod>[] {
  const rank = (m: DeepReadonly<AuthMethod>): number => (m.kind === 'key' ? 1 : 0);
  return [...(test?.methods ?? [])].sort((a, b) => rank(a) - rank(b));
}

/** A key method's values, ready to send: every required one filled. `missing`: the first required one left empty. */
export function keyValues(
  m: DeepReadonly<AuthMethod>,
  typed: Readonly<Record<string, string>>,
): { values: { key: string; value: string; secret: boolean }[]; missing?: string; oneOf?: string[][] } {
  const values: { key: string; value: string; secret: boolean }[] = [];
  for (const v of m.vars ?? []) {
    const value = (typed[v.name] ?? '').trim();
    if (value === '') {
      if (!v.optional) return { values, missing: v.label || v.name };
      continue;
    }
    values.push({ key: v.name, value, secret: v.secret });
  }
  // one group of its boxes filled (Vertex AI: the key, or the project and the location; ADR-0167): else the groups,
  // as their boxes' labels
  const groups = m.oneOf ?? [];
  const filled = (g: readonly string[]): boolean => g.every((n) => values.some((v) => v.key === n));
  if (groups.length > 0 && !groups.some(filled)) {
    const label = (n: string): string => {
      const v = (m.vars ?? []).find((x) => x.name === n);
      return v?.label || n;
    };
    return { values, oneOf: groups.map((g) => g.map(label)) };
  }
  return { values };
}
