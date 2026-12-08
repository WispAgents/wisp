// New task's Sandbox pick (ADR-0192 §7), all but its handle: loaded after the first screen with the commands it asks
// (pick.ts holds the handle the shell calls). `sandbox.info` says whether a grid makes sandboxes and names the user's destinations;
// `sandbox.dest.list`, asked only when there are some, says each one's state: the rows Run on lists, with their words.
import { createSignal } from 'solid-js';
import type { PeerId, PluginClient } from '@wisp/client';
import type { LaunchChoice } from '@wisp/shell';
import { info } from './commands.ts';
import { destList } from './dest-commands.ts';
import { GRID, choicesOf } from './dest-choices.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

/** One row of "Run the sandbox on", its words in. */
export interface Row {
  readonly id: string;
  readonly label: string;
  readonly icon: 'laptop' | 'box' | 'grid' | 'cloud';
  readonly hint?: string;
  /** it can't take a sandbox now (not set up, its provider off) */
  readonly off: boolean;
}

export interface Loaded {
  readonly canMake: boolean;
  readonly rows: readonly Row[];
  readonly default?: string | undefined;
}

export async function load(c: PluginClient): Promise<Loaded> {
  const peer = c.home as PeerId;
  const i = await c.run(info, { peer }).catch(() => undefined);
  const gridOn = i?.enabled ?? false;
  const own = i?.destinations ?? [];
  if (own.length === 0) return { canMake: gridOn, rows: [] };
  const l = await c.run(destList, { peer }).catch(() => undefined);
  const rows = choicesOf(l?.destinations ?? [], gridOn, l?.default).map(
    (x): Row => ({
      id: x.name,
      label: x.name === GRID ? t('sandbox.pick.grid') : x.name,
      icon: x.icon as Row['icon'],
      ...(x.hint && { hint: x.hint === 'count' ? t('sandbox.pick.count', { active: x.active ?? 0, max: x.max ?? 0 }) : t(`sandbox.pick.${x.hint}`) }),
      off: x.off,
    }),
  );
  return { canMake: true, rows, default: l?.default ?? undefined };
}

const [got, setGot] = createSignal<Loaded>({ canMake: false, rows: [] });
/** the one picked in Run on (kept while this app runs); none: the default */
const [chosen, setChosen] = createSignal<string | undefined>(undefined);

/** Ask now; the rows change when it answers. */
export function refresh(c: PluginClient): void {
  void load(c).then(setGot, () => setGot({ canMake: false, rows: [] }));
}

/** Where a sandbox started now goes: the picked one while it can take one, else the default (none: the server's). */
function goingTo(): Row | undefined {
  const ok = (n: string | undefined): Row | undefined => (n ? got().rows.find((r) => r.id === n && !r.off) : undefined);
  return ok(chosen()) ?? ok(got().default);
}

export const offered = (): boolean => got().canMake;

/** The pill's words: "Sandbox · aws-work", or plain Sandbox. */
export function pillLabel(): string {
  const at = goingTo();
  return at ? t('sandbox.pill.at', { name: at.label }) : t('sandbox.pill');
}

/** Run on's "Run the sandbox on" rows. */
export function choices(): readonly LaunchChoice[] {
  const at = goingTo()?.id;
  return got().rows.map((r) => ({ id: r.id, label: r.label, icon: r.icon, ...(r.hint !== undefined && { hint: r.hint }), on: r.id === at, disabled: r.off }));
}

export const choose = (id: string): void => void setChosen(id);

/** The destination a launch names: the picked one while it can take one, unless the prompt names its own (`@name …`). */
export function destinationFor(prompt: string): string | undefined {
  if (/^\s*@(grid|[a-z][a-z0-9-]{0,31})\s+\S/.test(prompt)) return undefined;
  const c = chosen();
  return c !== undefined && goingTo()?.id === c ? c : undefined;
}
