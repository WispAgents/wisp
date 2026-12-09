// wisp.sandbox's destination commands as Settings → Sandboxes runs them (ADR-0192 §7). Keys go out once, in
// `sandbox.dest.add`, and never come back: a destination says which of its keys are set, never their values.
import { defineCommand, type PeerId } from '@wisp/client';
import './i18n/lazy.ts';

/** One of a provider's settings (`FieldSpec`): a secret one is a key, kept in this computer's secrets. */
export interface FieldSpec {
  readonly key: string;
  readonly label: string;
  readonly secret: boolean;
  readonly optional: boolean;
  readonly default?: string;
  readonly help?: string;
}

/** A provider this wisp can make sandboxes with (`ProviderView`), and what it found here already. */
export interface ProviderView {
  readonly id: string;
  readonly label: string;
  readonly local: boolean;
  readonly tokenUrl?: string;
  readonly scopes?: readonly string[];
  readonly fields: readonly FieldSpec[];
  readonly detected?: { readonly config: Readonly<Record<string, unknown>>; readonly found?: string } | null;
}

/** A destination as Settings shows it (`DestView`). */
export interface DestView {
  readonly name: string;
  readonly provider: string;
  readonly label: string;
  readonly config: Readonly<Record<string, unknown>>;
  /** the keys that are set (never their values) */
  readonly secrets: readonly string[];
  readonly bootstrappedAt?: number | null;
  readonly active: number;
  readonly maxSandboxes: number;
  readonly maxLifetimeHours: number;
  readonly default: boolean;
  /** its provider's plugin is off */
  readonly missing: boolean;
}

export interface DestList {
  /** `sandbox.byoc` is on */
  readonly on: boolean;
  readonly default?: string | null;
  readonly destinations: readonly DestView[];
}

/** One step of a setup as it went (`SetupStep`): `done`, `failed`, `skipped`, or still going. */
export interface SetupStep {
  readonly id: string;
  readonly label: string;
  readonly state: string;
  readonly detail?: string;
}

export interface DestSetup {
  readonly destination: DestView;
  readonly steps: readonly SetupStep[];
}

export interface DestTest {
  readonly destination: DestView;
  readonly status: { readonly ready: boolean; readonly message: string; readonly note?: string };
}

const none = { optimistic: 'none' as const };
// refusals show where they happened (the row, the dialog): `quiet`, no toast
const quiet = { ...none, quiet: true };
export const destList = defineCommand<{ peer: PeerId }, DestList>({ id: 'sandbox.dest.list', owner: (a) => a.peer, wire: () => ({}), ...none, pending: 'the Destinations group' });
export const providers = defineCommand<{ peer: PeerId }, { providers: readonly ProviderView[] }>({
  id: 'sandbox.providers',
  owner: (a) => a.peer,
  wire: () => ({}),
  ...none,
  pending: 'the Add destination dialog (its provider tiles)',
});
export const destAdd = defineCommand<
  { peer: PeerId; name: string; provider: string; config: Readonly<Record<string, unknown>>; secrets: Readonly<Record<string, string>> },
  DestView
>({
  id: 'sandbox.dest.add',
  owner: (a) => a.peer,
  wire: (a) => ({ name: a.name, provider: a.provider, config: a.config, secrets: a.secrets }),
  ...quiet,
  pending: 'Set up in the Add destination dialog',
});
export const destSetup = defineCommand<{ peer: PeerId; name: string }, DestSetup>({ id: 'sandbox.dest.setup', owner: (a) => a.peer, wire: (a) => ({ name: a.name }), ...quiet, pending: 'the row (Setting up…)' });
export const destRefresh = defineCommand<{ peer: PeerId; name: string }, DestSetup>({ id: 'sandbox.dest.refresh', owner: (a) => a.peer, wire: (a) => ({ name: a.name }), ...quiet, pending: 'the row (Refreshing…)' });
export const destTest = defineCommand<{ peer: PeerId; name: string }, DestTest>({ id: 'sandbox.dest.test', owner: (a) => a.peer, wire: (a) => ({ name: a.name }), ...quiet, pending: 'the row (Testing…)' });
export const destRemove = defineCommand<{ peer: PeerId; name: string; force: boolean; teardown: boolean }, DestList>({
  id: 'sandbox.dest.remove',
  owner: (a) => a.peer,
  wire: (a) => ({ name: a.name, force: a.force, teardown: a.teardown }),
  ...quiet,
  pending: 'the row (it goes at once)',
});
export const setDefault = defineCommand<{ peer: PeerId; name: string }, DestList>({ id: 'sandbox.default', owner: (a) => a.peer, wire: (a) => ({ name: a.name }), ...quiet, pending: 'the Default chip moves at once' });
