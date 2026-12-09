// What New task's Sandbox pick needs from a destination list (ADR-0192 §7, mock A): small, as it loads with the first
// screen (pick.ts); the rest of what Settings shows is in dest-model.ts, loaded with the pane.
import type { IconName } from '@wisp/ui';
import type { DestView } from './dest-commands.ts';

/** The grid's own name (`grid`): never a destination's. */
export const GRID = 'grid';

/** A provider's mark: this computer's for the local ones, a cloud for the rest. */
export function markOf(provider: string): IconName {
  if (provider === 'sbx') return 'laptop';
  if (provider === 'docker') return 'box';
  if (provider === GRID) return 'grid';
  return 'cloud';
}

/** The words a destination's row says under its name. */
export type DestState =
  | { readonly kind: 'missing' }
  | { readonly kind: 'unset' }
  | { readonly kind: 'ready'; readonly active: number; readonly max: number };

export function stateOf(d: DestView): DestState {
  if (d.missing) return { kind: 'missing' };
  if (d.bootstrappedAt === null || d.bootstrappedAt === undefined) return { kind: 'unset' };
  return { kind: 'ready', active: d.active, max: d.maxSandboxes };
}

/** One place New task's Sandbox pick offers (`Run the sandbox on`). */
export interface DestChoice {
  /** a destination's name, or `grid` */
  readonly name: string;
  readonly icon: IconName;
  /** default · 2 of 5 · not set up · its provider is off */
  readonly hint: 'default' | 'unset' | 'missing' | 'count' | '';
  readonly active?: number;
  readonly max?: number;
  /** it can't take a sandbox now (not set up, its provider off) */
  readonly off: boolean;
}

/** The pick's list: the grid when this wisp is signed in to one that makes sandboxes, then each destination. */
export function choicesOf(list: readonly DestView[], gridOn: boolean, def: string | null | undefined): DestChoice[] {
  const grid: DestChoice[] = gridOn ? [{ name: GRID, icon: markOf(GRID), hint: def === GRID ? 'default' : '', off: false }] : [];
  return [
    ...grid,
    ...list.map((d): DestChoice => {
      const s = stateOf(d);
      if (s.kind !== 'ready') return { name: d.name, icon: markOf(d.provider), hint: s.kind, off: true };
      return d.default ? { name: d.name, icon: markOf(d.provider), hint: 'default', off: false } : { name: d.name, icon: markOf(d.provider), hint: 'count', active: s.active, max: s.max, off: false };
    }),
  ];
}

/** Where a sandbox started now would go: the picked one while it's still offered and can take one, else the default
 *  (the server's own when none is picked: undefined). */
export function goingTo(picked: string | undefined, choices: readonly DestChoice[], def: string | null | undefined): string | undefined {
  const ok = (n: string | null | undefined): n is string => !!n && choices.some((c) => c.name === n && !c.off);
  if (ok(picked)) return picked;
  return ok(def) ? def : undefined;
}

/** The prompt names its own destination first (`@aws-work fix it`): the server reads it there, over any pick. */
export const namesDestination = (prompt: string): boolean => /^\s*@(grid|[a-z][a-z0-9-]{0,31})\s+\S/.test(prompt);
