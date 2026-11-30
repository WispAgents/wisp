// Burn-rate watch (TRY-37, ADR-0150), DOM-free: each harness version's plan per 1M tokens on an account, grouped by
// window and model for the kit's PlanCompare, the jump card's words and Copy report.
import { tokenWords } from './plan.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

/** budget-api BurnRate */
export interface BurnRate {
  readonly window: string;
  readonly label: string;
  readonly model: string;
  readonly version: string;
  readonly perM: number;
  readonly tokens: number;
  readonly runs: number;
  readonly enough: boolean;
  readonly since: number;
}

/** budget-api BurnJump: `to` takes `ratio` times `from`'s plan per token */
export interface BurnJump {
  readonly id: string;
  readonly window: string;
  readonly label: string;
  readonly model: string;
  readonly from: string;
  readonly to: string;
  readonly ratio: number;
  readonly fromPerM: number;
  readonly toPerM: number;
}

export interface BurnRow {
  readonly model: string;
  readonly words: string;
  readonly accounts: readonly { readonly label: string; readonly parts: readonly string[] }[];
}

const num = (x: number): string => (x >= 10 ? x.toFixed(1) : x.toFixed(2));
const perM = (x: number): string => t('budget.burn.perM', { pct: num(x) });

/** One row per window and model (in the server's order: newest version first), one entry per version. */
export function burnRows(list: readonly BurnRate[]): BurnRow[] {
  const out: { model: string; words: string; accounts: { label: string; parts: string[] }[] }[] = [];
  for (const r of list) {
    let row = out.find((x) => x.model === r.model && x.words === r.label);
    if (!row) out.push((row = { model: r.model, words: r.label, accounts: [] }));
    const parts = [perM(r.perM), t('budget.burn.tokens', { n: tokenWords(r.tokens) })];
    if (!r.enough) parts.push(t('budget.burn.few'));
    row.accounts.push({ label: r.version, parts });
  }
  return out;
}

/** The card: "Antigravity 1.5.17 uses 4.0x the plan per token of 1.5.16", and the numbers behind it. */
export function burnLines(j: BurnJump, name: string): { title: string; text: string } {
  return {
    title: t('budget.burn.jump', { name, to: j.to, ratio: j.ratio.toFixed(1), from: j.from }),
    text: t('budget.burn.jumpWhy', { model: j.model, to: j.to, toPct: num(j.toPerM), label: j.label, from: j.from, fromPct: num(j.fromPerM) }),
  };
}

/** What Copy report puts on the clipboard: every version's rate, for an issue on the harness's tracker. */
export function burnReport(name: string, account: string, list: readonly BurnRate[]): string {
  const head = `${name}${account ? ` (${account})` : ''}: ${t('budget.burn.what')}`;
  return [head, ...list.map((r) => `- ${r.version} · ${r.model} · ${r.label}: ${perM(r.perM)}, ${tokenWords(r.tokens)} tokens over ${r.runs} runs`)].join('\n');
}
