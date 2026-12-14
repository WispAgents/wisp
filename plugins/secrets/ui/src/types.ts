// wisp.secrets' shapes, as plugins/secrets/api/src/lib.rs serializes them (ADR-0190). None carries a value: a request,
// an entry and a field say a name, a reference or a state, never what the secret is.

export const KIND = { request: 'secrets_request' } as const;
export const ENABLED = 'secrets.enabled';

export type ProviderState = '' | 'ok' | 'locked' | 'waiting' | 'missing' | 'failing' | 'off';

export interface ProviderStatus {
  readonly id: string;
  readonly label: string;
  readonly state: ProviderState;
  /** `desktop` (the 1Password app signs op in) or `service` (a service-account token) */
  readonly how: string;
  readonly hasToken: boolean;
  readonly account?: string;
  readonly version?: string;
  readonly message?: string;
  readonly installUrl?: string;
}

export interface Status {
  readonly enabled: boolean;
  readonly providers: readonly ProviderStatus[];
}

export interface Vault {
  readonly id: string;
  readonly name: string;
}

export interface Item {
  readonly id: string;
  readonly title: string;
  readonly vault?: string;
  readonly category?: string;
}

export interface Field {
  readonly id: string;
  readonly label: string;
  readonly reference: string;
  readonly concealed: boolean;
}

/** `value` (stored here) · `reference` (read from a vault at launch) · `task` (given to a task that asked) · `wisp`
 *  (wisp's own: a connector's sign-in, a machine's key; read-only) */
export interface Entry {
  readonly name: string;
  readonly kind: 'value' | 'reference' | 'task' | 'wisp';
  readonly reference?: string;
  readonly provider?: string;
  readonly taskId?: string;
}

export type RequestState = 'waiting' | 'provided' | 'declined' | 'gone';

/** An agent's secret request, as its row on the task's topic says it. */
export interface Request {
  readonly id: string;
  readonly taskId: string;
  readonly name: string;
  readonly reason: string;
  readonly state: RequestState;
  readonly source?: string;
  readonly item?: string;
  readonly at: number;
  readonly answeredAt?: number;
}

/** The store row: snake_case columns (plugins/secrets/host/src/store.rs). */
export interface RequestRow {
  readonly id: string;
  readonly task_id: string;
  readonly name: string;
  readonly reason: string;
  readonly state: RequestState;
  readonly source: string;
  readonly item: string;
  readonly at: number;
  readonly answered_at: number;
}

export function requestOf(r: RequestRow): Request {
  return { id: r.id, taskId: r.task_id, name: r.name, reason: r.reason, state: r.state, source: r.source, item: r.item, at: r.at, answeredAt: r.answered_at };
}
