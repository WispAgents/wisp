// The harness · model picker's data (v1 runner-picker.js), DOM-free: what each harness offers (runtime.agents), the
// models matching what's typed (by label or id, the harness's name too), and the thinking levels the pick allows.

import type { BrowserCan } from './browser-pick.ts';
import { defineCommand, ownerOf, type Client, type EntityKey, type EntityReader, type PeerId } from '@wisp/client';
import { useDerived } from '@wisp/ui/pure';
import { createEffect, createSignal, onCleanup, type Accessor } from 'solid-js';
import { defaultModels } from './default-models.ts';
import { effortWord, modelWords } from './run-words.ts';

export interface AgentModel {
  readonly id: string;
  readonly label: string;
  readonly hint?: string;
  readonly efforts?: readonly string[];
  /** the default's (`id` ''): the model it runs, as the harness's own config names it ("Opus"), when it can tell */
  readonly resolves?: string;
}
export interface AgentOffer {
  readonly id: string;
  readonly name: string;
  readonly available: boolean;
  /** false: installed but signed out (runtime.agents `signedIn`); the picker offers its sign-in */
  readonly signedIn?: boolean | null;
  readonly models: readonly AgentModel[];
  readonly efforts: readonly string[];
  /** its detect hasn't answered yet (the `harnesses` topic, ADR-0066): the rest is what was known before */
  readonly checking?: boolean;
  /** what it can do with a browser here (`AgentStatus.browser`, ADR-0128); a wisp from before it says nothing */
  readonly browser?: BrowserCan;
  /** found, but its own check failed (`AgentStatus.error`: an ACP agent whose Test didn't get through, ADR-0158) */
  readonly error?: string | null;
}

/** What `agent`'s Default runs, by name, when its harness can tell (HarnessModel.resolves, read from its own config by
 *  its plugin, never a run): "Opus"; else `fallback` ("Default"). UX 2026-11-18 #9: the chip names the real model. */
export function defaultWord(rows: readonly HarnessTopicRow[], agent: string, fallback: string): string {
  return rows.find((r) => r.id === agent)?.agent.models.find((m) => m.id === '')?.resolves || fallback;
}

/** What Default runs, by name, for `peer`'s harnesses in `cwd` (owner's delegate 2026-11-18: what the harness will
 *  run): the folder's answer (runtime.defaultModel, asked once per computer, harness and folder, and again for a new
 *  folder), else this computer's (the harnesses topic, watched passively: it never wakes a sleeping box), else
 *  `fallback`. So the pill names the model without the picker opening first. */
export function useDefaultWords(
  client: Pick<Client, 'scope' | 'peers' | 'entities' | 'commands'>,
  peer: () => string,
  cwd: () => string | undefined = () => undefined,
): (agent: string, fallback: string) => string {
  createEffect(() => {
    const scope = client.scope.child('default-models');
    client.peers.watch(peer() as PeerId, HARNESSES_TOPIC, scope, { passive: true });
    onCleanup(() => scope.dispose());
  });
  const rows = useHarnessRows(client.entities, peer);
  // the client's one store (default-models.ts): asked once per computer, harness and folder, shared with every reader
  const store = defaultModels(client);
  const there = (agent: string): string | undefined => store.word(peer(), agent, cwd());
  return (agent, fallback) => there(agent) ?? defaultWord(rows(), agent, fallback);
}

/** wisp.accounts' rows (Settings → Agents): each CLI's own sign-in as last asked (it asks them all at start). A
 *  harness's detect can't always tell (Claude Code's never does), so whether one is signed out is read here too. */
export const ACCOUNTS_TOPIC = 'plugin:wisp.accounts:harnesses';
interface SignInRow {
  readonly id?: string;
  readonly agent?: string;
  readonly account?: string;
  readonly signedIn?: boolean | null;
}

/** The harnesses on `peer` known signed out: wisp.accounts' harness rows that say so, and their own (not an account's)
 *  logins as last asked, a later "signed in" winning; plus the runtime's rows that say so. Once the runtime has settled
 *  a harness, its word stands: it knows a key, a provider of its own or another account runs it without that login. */
export function signedOutOf(harnessRows: readonly SignInRow[], logins: readonly SignInRow[], runtime: readonly HarnessTopicRow[]): ReadonlySet<string> {
  const out = new Set<string>();
  for (const r of runtime) if (r.agent.signedIn === false) out.add(r.id);
  for (const h of harnessRows) if (h.id && h.signedIn === false) out.add(h.id);
  for (const r of runtime) if (r.state === 'installed' && r.agent.signedIn !== false) out.delete(r.id);
  for (const l of logins) {
    if (!l.agent || l.account) continue;
    if (l.signedIn === false && !runtime.some((r) => r.id === l.agent && r.state === 'installed')) out.add(l.agent);
    else if (l.signedIn === true) out.delete(l.agent);
  }
  return out;
}

/** The harness a follow-up goes to when it must sign in first; '' when it's in, or when the last turn's own card
 *  (failed signed out, on that harness) already offers it and runs the turn again. */
export function signInBefore(agent: string, out: ReadonlySet<string>, last: { readonly agent?: string; readonly ext?: Readonly<Record<string, unknown>> } | undefined): string {
  const failed = (last?.ext?.['wisp.runtime'] as { readonly authFailed?: boolean } | undefined)?.authFailed === true;
  return !out.has(agent) || (failed && last?.agent === agent) ? '' : agent;
}

/** `peer`'s harnesses known signed out (signedOutOf), following wisp.accounts' topic, watched passively. */
export function useSignedOut(client: Pick<Client, 'scope' | 'peers' | 'entities'>, peer: () => string, runtime: Accessor<readonly HarnessTopicRow[]>): Accessor<ReadonlySet<string>> {
  createEffect(() => {
    const scope = client.scope.child('signed-out');
    client.peers.watch(peer() as PeerId, ACCOUNTS_TOPIC, scope, { passive: true });
    onCleanup(() => scope.dispose());
  });
  const rows = (e: string): SignInRow[] =>
    client.entities
      .keys(e)()
      .filter((k) => ownerOf(k) === peer())
      .map((k) => client.entities.row<SignInRow>(e, k as EntityKey)() as SignInRow | undefined)
      .filter((r): r is SignInRow => r !== undefined);
  return useDerived(() => signedOutOf(rows('accounts.harness'), rows('accounts.login'), runtime()));
}

/** wisp.runtime's `harnesses` topic (ADR-0066): every harness at once as checking, each as its detect lands. */
export const HARNESSES_TOPIC = 'plugin:wisp.runtime:harnesses';
export const HARNESS_ROW = 'runtime.harness';

/** A row on it (plugins/runtime/api/bindings/runtime/HarnessRow.ts). */
export interface HarnessTopicRow {
  readonly id: string;
  readonly ord: number;
  readonly state: 'checking' | 'installed' | 'missing';
  readonly agent: Omit<AgentOffer, 'checking'>;
}

/** `peer()`'s rows on the harnesses topic, following each row as its detect settles (Checking… → found or missing). Through
 * useDerived (round 324): a createMemo over the keys read each row once, so a row that settled after its key showed
 * stayed Checking… until the picker reopened. */
export function useHarnessRows(entities: Pick<EntityReader, 'keys' | 'row'>, peer: () => string): Accessor<HarnessTopicRow[]> {
  return useDerived(() =>
    entities
      .keys(HARNESS_ROW)()
      .filter((k) => ownerOf(k) === peer())
      .map((k) => entities.row<HarnessTopicRow>(HARNESS_ROW, k as EntityKey)() as HarnessTopicRow | undefined)
      .filter((r): r is HarnessTopicRow => r !== undefined),
  );
}

/** What the picker offers: the topic's rows in their order, each marked while it's checking; none yet (a wisp that
 * has no such topic): what `runtime.agents` answered. */
export function offersFrom(rows: readonly HarnessTopicRow[], answered: readonly AgentOffer[] | undefined): readonly AgentOffer[] {
  if (rows.length === 0) return answered ?? [];
  return [...rows].sort((a, b) => a.ord - b.ord).map((r) => ({ ...r.agent, id: r.id, ...(r.state === 'checking' && { checking: true }) }));
}

/** A harness row's state in the picker: still checking, ready, signed out (picked, it signs in), found but failing its
 *  own check (it can't start: its pane says why), or not set up here. */
export type OfferState = 'checking' | 'ready' | 'signedOut' | 'failing' | 'missing';
export function offerState(a: Pick<AgentOffer, 'available' | 'signedIn' | 'checking'> & { readonly error?: string | null | undefined }): OfferState {
  if (a.checking) return 'checking';
  if (a.signedIn === false) return 'signedOut';
  if (a.available && a.error) return 'failing';
  return a.available ? 'ready' : 'missing';
}

/** It can't run here: not set up, or found and failing its own check. */
export const cantRun = (s: OfferState): boolean => s === 'missing' || s === 'failing';

/** The order rows show in while the picker is open: the ones already shown keep their place (a harness that settles
 * never jumps), new ones go after them; `next` is the order a fresh look would use. */
export function keepOrder(shown: readonly string[], next: readonly AgentOffer[]): AgentOffer[] {
  const at = new Map(shown.map((id, i) => [id, i]));
  return next
    .map((a, i) => ({ a, k: at.get(a.id) ?? shown.length + i }))
    .sort((x, y) => x.k - y.k)
    .map((x) => x.a);
}
export interface Runner {
  readonly agent: string;
  /** '' : the harness's default */
  readonly model: string;
  /** '' : the harness's default */
  readonly effort: string;
  /** one of the harness's accounts (wisp.accounts' `accounts.list` id); unset or '': Auto, your saved one */
  readonly account?: string;
  /** that account's name, for the bar's words (not sent) */
  readonly accountLabel?: string;
  /** the model's name, for the bar's words (not sent) */
  readonly modelLabel?: string;
}

/** The model's name a button shows (v1 paintRunnerBtn: the label of one of the harness's models, else `Default`): its
 * label when the pick knows it, '' (the harness's default) for no model or an id the harness doesn't list. */
export const modelWord = (r: { readonly model: string; readonly modelLabel?: string | undefined }): string => (r.model && r.modelLabel ? r.modelLabel : '');

/** One of a harness's accounts as `accounts.list` gives it (wisp.accounts' AccountView). */
export interface AccountOffer {
  readonly id: string;
  readonly label: string;
  readonly email?: string;
  readonly plan?: string;
  readonly default?: boolean;
  readonly state?: 'ready' | 'limit' | 'signedOut';
  readonly until?: number | null;
}

/** The account choice under the models (v1 runner-picker.js paintAccounts): Auto, then each account in your order,
 * only when the harness has two or more. A signed-out one can't be picked; one at its limit can (wisp never
 * switches for you), and says so. */
export function accountChoices(
  accounts: readonly AccountOffer[],
  words: { readonly auto: string; readonly autoHint: string; readonly limit: string; readonly out: string },
): { value: string; label: string; hint?: string; disabled?: boolean }[] {
  if (accounts.length < 2) return [];
  return [
    { value: '', label: words.auto, hint: words.autoHint },
    ...accounts.map((a) => {
      const line = [a.email, a.plan].filter(Boolean).join(' · ');
      if (a.state === 'signedOut') return { value: a.id, label: a.label, hint: words.out, disabled: true };
      if (a.state === 'limit') return { value: a.id, label: a.label, hint: words.limit };
      return { value: a.id, label: a.label, ...(line && { hint: line }) };
    }),
  ];
}

/** The account a task starts on: the pick while it's still one of the harness's and signed in, else Auto (''). */
export function accountFor(accounts: readonly AccountOffer[], want: string | undefined): string {
  if (!want || accounts.length < 2) return '';
  const a = accounts.find((x) => x.id === want);
  return a && a.state !== 'signedOut' ? a.id : '';
}

/** The models to show for `agent`, the Default first, narrowed by `query` (the harness's own name matches all). */
export function modelsFor(agents: readonly AgentOffer[], agent: string, query: string): AgentModel[] {
  const a = agents.find((x) => x.id === agent);
  if (!a) return [];
  const all = [{ id: '', label: 'Default' }, ...a.models.filter((m) => m.id !== '')];
  const q = query.trim().toLowerCase();
  if (!q || a.name.toLowerCase().includes(q)) return all;
  return all.filter((m) => m.label.toLowerCase().includes(q) || m.id.toLowerCase().includes(q));
}

/** Harnesses whose name or a model matches `query` (all of them when it's empty); set up ones first. */
export function harnessesFor(agents: readonly AgentOffer[], query: string): AgentOffer[] {
  const q = query.trim().toLowerCase();
  const hit = (a: AgentOffer): boolean => !q || a.name.toLowerCase().includes(q) || a.models.some((m) => m.label.toLowerCase().includes(q) || m.id.toLowerCase().includes(q));
  // a signed-out one can be picked to sign in, so it sits with the set-up ones
  // and one still checking (ADR-0066): most are there, and it shouldn't drop below the rest until it's known
  const usable = (a: AgentOffer): number => Number(a.available || a.signedIn === false || a.checking === true);
  return agents.filter(hit).sort((a, b) => usable(b) - usable(a));
}

/** The thinking levels of a pick: the model's own, else the harness's. */
export function effortsFor(agents: readonly AgentOffer[], r: Runner): readonly string[] {
  const a = agents.find((x) => x.id === r.agent);
  if (!a) return [];
  const m = a.models.find((x) => x.id === r.model);
  return m?.efforts ?? a.efforts;
}

/** The bar's words: "Claude Code · Opus", "Codex" (its default model), with the thinking level when set. */
export function runnerWords(agents: readonly AgentOffer[], r: Runner, name: (id: string) => string): string {
  const a = agents.find((x) => x.id === r.agent);
  // the picker's words: the offer's label, else a Claude id in words; the thinking level in words (QA r15 #3)
  const model = a?.models.find((m) => m.id === r.model)?.label ?? (r.model ? modelWords(r.model) : '');
  return [name(r.agent), model, effortWord(r.effort), r.account ? (r.accountLabel ?? r.account) : ''].filter(Boolean).join(' · ');
}

/** The run a task's next follow-up takes when the reply box picks none: its own harness, model and thinking (runtime
 *  keeps them, run.rs apply_opts). QA desktop r3 #1: the screen said "Default" while the task ran on Opus. */
export function taskRunner(s: { readonly agent: string; readonly summary: Readonly<Record<string, unknown>> }): Runner {
  const str = (v: unknown): string => (typeof v === 'string' ? v : '');
  return { agent: s.agent, model: str(s.summary['model']), effort: str(s.summary['effort']) };
}

export { effortWord } from './run-words.ts';

/** "Claude Code · opus · High": a run in words, `defaultModel` where it picked none. */
export const runWords = (name: string, r: Pick<Runner, 'model' | 'effort'>, defaultModel: string): string => [name, r.model ? modelWords(r.model) : defaultModel, effortWord(r.effort)].filter(Boolean).join(' · ');

/** A reply's own harness · model (the reply box's pick) as runtime.followUp's `run`; none: the task's own. The pick names
 *  its model and thinking, '' for its harness's default (runtime run.rs apply_opts takes them as named). */
export function runPick(r: Runner | undefined): { agent: string; model: string; effort: string } | undefined {
  return r ? { agent: r.agent, model: r.model, effort: r.effort } : undefined;
}

/** A plan's usage window as `budget.view` gives it (0–1 used). */
export interface PlanWindow {
  readonly label: string;
  readonly used: number;
  readonly resetsAt?: number | null;
}

/** How much of a harness's plan is gone (v1 runner-picker.js fullest): its fullest window over its accounts. */
export function fullest(accounts: readonly { readonly windows: readonly PlanWindow[] }[]): PlanWindow | undefined {
  let out: PlanWindow | undefined;
  for (const a of accounts) for (const w of a.windows) if (Number.isFinite(w.used) && (!out || w.used > out.used)) out = w;
  return out;
}

/** v1's quiet line under a harness: "5h 42% used" (whole percents, rounded down). */
export const usedPct = (w: PlanWindow): number => Math.floor(w.used * 100);

/** A harness's plan windows per account (wisp.budget's `budget.view`); quiet: no budget plugin, no ring, no toast. */
export const planWindows = defineCommand<{ peer: string; agent: string }, { account?: string; windows: PlanWindow[] }[]>({
  id: 'budget.view',
  owner: (a) => a.peer,
  wire: (a) => ({ agent: a.agent }),
  optimistic: 'none',
  pending: 'the harness chip\'s usage ring',
  quiet: true,
});

/** The harness chip's usage ring (UX 2026-11-18 #8): only once its fullest window passes 80%; past 95% it's nearly out. */
export function usageRing(w: PlanWindow | undefined): { pct: number; tone: 'warn' | 'bad'; label: string } | undefined {
  if (!w || !Number.isFinite(w.used) || w.used < 0.8) return undefined;
  const pct = Math.min(100, usedPct(w));
  return { pct, tone: pct >= 95 ? 'bad' : 'warn', label: w.label };
}

/** The ring for a harness's accounts as `budget.view` gives them: `account` the picked one ('': all, the fullest). */
export function ringOf(
  accounts: readonly { readonly account?: string; readonly windows: readonly PlanWindow[] }[] | undefined,
  account: string,
): { pct: number; tone: 'warn' | 'bad'; label: string } | undefined {
  if (!accounts) return undefined;
  return usageRing(fullest(account ? accounts.filter((a) => a.account === account) : accounts));
}
