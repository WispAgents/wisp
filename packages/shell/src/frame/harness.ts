// The coding agents as the screens name and mark them: what the harness plugins register (contract
// PluginUiDef.harnesses), never a list of the shell's own (ADR-0003). An agent no plugin describes is
// shown by its id; a new task runs on the default one (the first registered default, else the first).

import type { HarnessUiDef } from '../contract.ts';

export interface HarnessView {
  readonly name: string;
  readonly logo?: string;
}

export function harnessOf(all: readonly HarnessUiDef[], id: string): HarnessView {
  const h = all.find((x) => x.id === id);
  return h ? { name: h.name, ...(h.logo && { logo: h.logo }) } : { name: id };
}

/** The plugins' harnesses, then each one the runtime offers that no plugin describes (an ACP agent, ADR-0158), named as
 *  its harnesses-topic row says and ordered after them: a task on it is named, not shown by its id. */
export function withRuntimeNames(
  known: readonly HarnessUiDef[],
  rows: readonly { readonly id: string; readonly ord: number; readonly agent: { readonly name: string } }[],
): readonly HarnessUiDef[] {
  const have = new Set(known.map((h) => h.id));
  const extra: HarnessUiDef[] = [];
  for (const r of rows) {
    if (have.has(r.id) || !r.agent.name) continue;
    have.add(r.id);
    extra.push({ id: r.id, name: r.agent.name, order: 10_000 + r.ord });
  }
  return extra.length === 0 ? known : [...known, ...extra.sort((a, b) => (a.order ?? 0) - (b.order ?? 0))];
}

export const defaultHarness = (all: readonly HarnessUiDef[]): string | undefined => (all.find((h) => h.default) ?? all[0])?.id;
