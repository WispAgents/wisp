// The server's budgets (ADR-0011, plan §8), the one list of the numbers: `SERVER_BUDGETS` is gated in PR CI by
// spikes/server-budgets (ADR-0080, ADR-0082), `EVENT_BUDGETS` by spikes/events (not a CI step). The app's are in
// apps/native/budgets.json (tools/native-size.ts, ADR-0229).

/** `wisp serve`'s budgets (plan §8) on a home of 5 000 tasks, measured and gated in PR CI by `spikes/server-budgets` (it
 * exits 1 on a miss; its constants must equal these: tools/test/budgets.test.ts). */
export const SERVER_BUDGETS = {
  /** process start → the first successful HTTP response: the median of 5 rounds, each the median of 5 restarts (ADR-0089) */
  coldStartMs: 150,
  /** the server's resident set once settled, after a client read the list */
  idleRssMb: 120,
  /** the UI's first read (`GET /api/events?fresh=list` → the list snapshot's first page, ADR-0081), the median of 5
   * rounds of 12 reads (ADR-0089) */
  listMs: 5,
  /** a running task's output written → each client's patch carrying it, p99; 10 tasks streaming, 4 clients (ADR-0082);
   * the median of 3 rounds' p99 (ADR-0089) */
  patchP99Ms: 150,
  /** durable events a second into the event log, 1 000 a transaction (spikes/events' `append_rate`) */
  appendPerS: 20_000,
  /** bytes the store wrote (WAL + database growth) ÷ the activity the 10 streaming tasks kept, at real agents' step
   * sizes and rates (ADR-0085: a ratchet, lowered by each cut that lands; ADR-0088: 48 → 44, other plugins' per-turn
   * commits cut, 35.9–39.4 measured on macOS; Linux reads ~1.5 above) */
  writeAmplification: 44,
} as const;

/** The durable event log's budgets (ADR-0044), measured and gated by `spikes/events` (it exits 1 on a miss). */
export const EVENT_BUDGETS = {
  /** emit → in-process handler, p99 */
  emitToHandlerP99Ms: 1,
  /** durable appends a second: the server's budget, gated in PR CI by spikes/server-budgets */
  durableAppendPerS: SERVER_BUDGETS.appendPerS,
  /** replay of 100 000 events to a durable subscription */
  replay100kMs: 1_000,
  /** the events:* topic to a client, p99 (the sync path's budget: spikes/sync-bench-rs) */
  topicP99Ms: 150,
  /** write amplification of a bulk append (one session streaming 2 MB in 5 000 events: the runtime bench, ADR-0085) */
  writeAmplification: 15,
} as const;
