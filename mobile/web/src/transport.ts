// A saved computer as a @wisp/client Transport (plan §7.2.2, §7.3.1). Every connect asks the native
// side how to reach it first: an SSH tunnel may have come back on another local port, a grid's
// device token may have been renewed. Then it is plain HTTP sync (httpTransport): SSE over fetch
// on GET /api/events, POSTs for sub/unsub/window/mutate, with `Authorization: Bearer <token>`.

import type { ClientMessage } from '@wisp/protocol';
import { httpTransport, PeerDown, type FetchLike, type Frame, type Transport } from '@wisp/client';
import { sshFailure, type Computer, type NativeBridge, type Reached } from './bridge.ts';
import type { StorageLike } from './migrate.ts';

export interface BridgeTransportOptions {
  /** the WebView's fetch by default */
  fetch?: FetchLike;
  /** the clock a hold is timed by (Date.now) */
  now?: () => number;
  /** a path under the computer's address: `/api/peer/<machine>` reaches a sandbox the computer keeps, through it
   *  (ADR-0192, as the desktop app's followMachines does on its own wisp) */
  via?: string;
}

const message = (err: unknown): string => (err instanceof Error ? err.message : String(err));

/** The token is the computer's own (server.json over SSH) or the grid's device token. */
const auth = (token: string): Record<string, string> => (token ? { authorization: `Bearer ${token}` } : {});

/**
 * A grid that put a box to sleep answers 503 with `{"asleep": true}` and doesn't start it for a
 * passive request. A 503 `{"waking": true}` is a box on its way up: retried, not asleep.
 */
export function gridAsleep(status: number, body: string): boolean {
  if (status !== 503) return false;
  try {
    const o: unknown = JSON.parse(body);
    return typeof o === 'object' && o !== null && (o as { asleep?: unknown }).asleep === true;
  } catch {
    return false;
  }
}

function httpFor(r: Reached, fetchFn: FetchLike | undefined, via = ''): Transport {
  const base = (r.kind === 'ssh' ? `http://127.0.0.1:${r.port}` : r.base.replace(/\/+$/, '')) + via;
  return httpTransport({ base, headers: () => auth(r.token), ...(fetchFn && { fetch: fetchFn }), ...(r.kind === 'grid' && { asleep: gridAsleep }) });
}

/**
 * R2-08: an SSH computer that refused the phone (a password it needs, a wrong one, a changed key) was tried again every
 * 15–60 s for as long as the app ran, and one never reached (a wrong address) the same, each a new SSH connect and the
 * background service flipping to Connecting. Such a computer is *held*: the sync's own retries fail at once with the
 * same reason, without asking the native side, until the person acts (opens it, signs in, trusts the key:
 * `releaseHold`) or, for one never reached, the hold's time is up (1, 5, then 15 minutes). A computer that has
 * answered once keeps the sync's usual backoff: it is probably just away.
 */
export const HOLD_MS: readonly number[] = [60_000, 300_000, 900_000];
interface Hold {
  readonly until: number;
  readonly reason: string;
  readonly fails: number;
}
const holds = new Map<string, Hold>(); // by saved computer id: outlives a transport made again for it
const reached = new Set<string>(); // the ids that have answered since the app started

/** Where the holds are kept across starts (the WebView's localStorage), and how many at most (one per saved computer;
 *  the newest are kept). An app started again tried each held computer again: a computer that needs a password was a
 *  new SSH connect on every start. */
export const HOLDS_KEY = 'wisp.phone.holds';
const HOLDS_MAX = 32;
let kept: Pick<StorageLike, 'getItem' | 'setItem'> | undefined;

/** Reads the holds kept by the last run and keeps them from now on. A hold for good is written as `until: null`. */
export function keepHolds(store: Pick<StorageLike, 'getItem' | 'setItem'> | undefined): void {
  kept = store;
  let raw: unknown;
  try {
    raw = JSON.parse(store?.getItem(HOLDS_KEY) ?? '[]');
  } catch {
    raw = [];
  }
  if (!Array.isArray(raw)) return;
  for (const e of raw.slice(-HOLDS_MAX) as unknown[]) {
    if (!Array.isArray(e) || typeof e[0] !== 'string') continue;
    const h = e[1] as { until?: unknown; reason?: unknown; fails?: unknown } | null;
    if (!h || typeof h.reason !== 'string' || typeof h.fails !== 'number') continue;
    const until = h.until === null ? Number.POSITIVE_INFINITY : typeof h.until === 'number' ? h.until : 0;
    if (until > 0) holds.set(e[0], { until, reason: h.reason, fails: h.fails });
  }
}

function saveHolds(): void {
  if (!kept) return;
  const live = [...holds].filter(([, h]) => h.until > 0).slice(-HOLDS_MAX);
  try {
    kept.setItem(HOLDS_KEY, JSON.stringify(live.map(([id, h]) => [id, { until: Number.isFinite(h.until) ? h.until : null, reason: h.reason, fails: h.fails }])));
  } catch {
    // a full or refused store: the holds stay in memory for this run
  }
}

function setHold(id: string, h: Hold | undefined): void {
  if (h) {
    holds.delete(id); // to the end: the newest are the ones kept
    holds.set(id, h);
  } else if (!holds.delete(id)) return;
  saveHolds();
}

/** The person acted on `id` (opened it, signed in, trusted its key) or its tunnel came up: try it now. */
export function releaseHold(id: string): void {
  const h = holds.get(id);
  if (h) setHold(id, { until: 0, reason: h.reason, fails: h.fails });
}

/** What a failed SSH connect holds, or undefined when the usual backoff is right. */
export function holdFor(reason: string, everReached: boolean, fails: number, now: number): Hold | undefined {
  const k = sshFailure(reason);
  if (k === 'password' || k === 'wrongPassword' || k === 'keyChanged') return { until: Number.POSITIVE_INFINITY, reason, fails };
  if (everReached) return undefined;
  return { until: now + (HOLD_MS[Math.min(fails, HOLD_MS.length) - 1] ?? 0), reason, fails };
}

export function bridgeTransport(bridge: NativeBridge, computer: Pick<Computer, 'id' | 'kind'>, o: BridgeTransportOptions = {}): Transport {
  let open: Transport | undefined; // the connection's own: posts go where its stream went

  const reach = async (): Promise<Reached> => {
    const now = (o.now ?? Date.now)();
    const held = computer.kind === 'ssh' ? holds.get(computer.id) : undefined;
    if (held && now < held.until) throw new PeerDown('unreachable', held.reason);
    try {
      const r = await bridge.connect(computer.id);
      reached.add(computer.id);
      setHold(computer.id, undefined);
      return r;
    } catch (err) {
      const reason = message(err);
      if (computer.kind === 'ssh') {
        setHold(computer.id, holdFor(reason, reached.has(computer.id), (held?.fails ?? 0) + 1, now));
      }
      throw new PeerDown('unreachable', reason);
    }
  };

  const transport: Transport = {
    kind: computer.kind,
    async *connect(params, signal): AsyncGenerator<Frame> {
      const r = await reach();
      if (signal.aborted) return;
      const http = httpFor(r, o.fetch, o.via);
      open = http;
      try {
        yield* http.connect(params, signal);
      } finally {
        if (open === http) open = undefined;
      }
    },
    post(m: ClientMessage, signal) {
      return open ? open.post(m, signal) : Promise.reject(new PeerDown('unreachable', 'not connected'));
    },
    // a plugin's own routes (an attached file's POST /uploads, a terminal's stream): where the stream went, or
    // reached afresh when it isn't open. Without these PeerHttp refused every route on the phone ("can't be reached")
    async request(r, signal) {
      const http = open ?? httpFor(await reach(), o.fetch, o.via);
      return http.request ? http.request(r, signal) : Promise.reject(new PeerDown('unreachable', 'no routes'));
    },
    async *events(path, signal) {
      const http = open ?? httpFor(await reach(), o.fetch, o.via);
      if (http.events) yield* http.events(path, signal);
    },
    // an answer's picture or video for a plain <img>/<video>, which sends no Bearer header and isn't on this page's
    // origin (https://localhost): through a tunnel, its local address (wisp trusts loopback); through the grid, a URL
    // the grid signed for this device (POST /_grid/media, an hour)
    async mediaUrl(path, signal) {
      const r = await reach();
      if (r.kind === 'ssh') return `http://127.0.0.1:${r.port}${path}`;
      return sign(r, path, signal);
    },
    // a My Stuff app (ADR-0199): over SSH the tunnel forwards its port too (its own origin, as on the computer, so
    // its storage and root paths work); through the grid, a one-time link to its preview address, for the in-app
    // browser (the preview's sign-in is a cookie a frame inside the app can't keep)
    async pageUrl(port, path, signal) {
      if (o.via) throw new Error('That computer’s pages open only on it.');
      const r = await reach();
      if (r.kind === 'ssh') {
        if (!bridge.forward) throw new Error('Update the wisp app to open this computer’s apps here.');
        return { url: `http://127.0.0.1:${await bridge.forward(computer.id, port)}${path}`, open: 'frame' };
      }
      return { url: await previewLink(r, port, path, o.fetch, signal), open: 'browser' };
    },
  };
  const sign = gridSigner(o.fetch);
  if (computer.kind !== 'grid') return transport;
  return { ...transport, wake: (signal) => wakeGrid(reach, o.fetch, signal) };
}

/** The grid's one-time link to a page on that computer's (or box's) `port` (`GET /_grid/preview`, as JSON). */
export async function previewLink(r: Extract<Reached, { kind: 'grid' }>, port: number, path: string, fetchFn: FetchLike | undefined, signal: AbortSignal): Promise<string> {
  const f: FetchLike = fetchFn ?? ((url, init) => globalThis.fetch(url, init));
  const res = await f(`${r.base}/_grid/preview?port=${port}&path=${encodeURIComponent(path)}`, {
    method: 'GET',
    headers: { accept: 'application/json', ...auth(r.token) },
    signal,
  });
  let v: { url?: unknown; error?: unknown } = {};
  try {
    v = JSON.parse(await res.text()) as typeof v;
  } catch {
    // not JSON: an older grid's redirect, or a page
  }
  if (res.status >= 400) throw new Error(typeof v.error === 'string' ? v.error : `${r.name}: HTTP ${res.status}`);
  if (typeof v.url !== 'string' || !/^https?:\/\//.test(v.url)) throw new Error(`${r.name} can’t show its pages here yet.`);
  return v.url;
}

const SIGN_MAX = 100; // the grid's own limit per POST /_grid/media

/**
 * Asks the grid to sign paths, the ones asked for in the same tick in one POST (an answer's pictures all render
 * together). Resolves each with its absolute URL; a refusal rejects them all.
 */
export function gridSigner(fetchFn: FetchLike | undefined): (r: Extract<Reached, { kind: 'grid' }>, path: string, signal: AbortSignal) => Promise<string> {
  const f: FetchLike = fetchFn ?? ((url, init) => globalThis.fetch(url, init));
  interface Ask {
    readonly path: string;
    readonly ok: (url: string) => void;
    readonly fail: (err: unknown) => void;
  }
  let queue: { r: Extract<Reached, { kind: 'grid' }>; asks: Ask[] } | undefined;
  const flush = async (r: Extract<Reached, { kind: 'grid' }>, asks: readonly Ask[]): Promise<void> => {
    for (let i = 0; i < asks.length; i += SIGN_MAX) {
      const part = asks.slice(i, i + SIGN_MAX);
      try {
        const res = await f(`${r.base}/_grid/media`, {
          method: 'POST',
          headers: { 'content-type': 'application/json', accept: 'application/json', ...auth(r.token) },
          body: JSON.stringify({ paths: part.map((a) => a.path) }),
          signal: new AbortController().signal, // shared by every ask in it: one leaving doesn't cancel the rest
        });
        if (res.status >= 400) throw new Error(`${r.name}: HTTP ${res.status}`);
        const urls = (JSON.parse(await res.text()) as { urls?: unknown }).urls;
        if (!Array.isArray(urls) || urls.length !== part.length) throw new Error(`${r.name}: no signed links`);
        part.forEach((a, n) => a.ok(`${r.base}${String(urls[n])}`));
      } catch (err) {
        for (const a of part) a.fail(err);
      }
    }
  };
  return (r, path, signal) =>
    new Promise<string>((ok, fail) => {
      if (signal.aborted) return fail(new Error('aborted'));
      if (!queue || queue.r.base !== r.base) {
        const q = { r, asks: [] as Ask[] };
        queue = q;
        queueMicrotask(() => {
          if (queue === q) queue = undefined;
          void flush(q.r, q.asks);
        });
      }
      queue.asks.push({ path, ok, fail });
    });
}

/**
 * The grid starts a box on any request that isn't passive (v1 grid/server.js boxEdge): one GET of
 * its /api/health does it. A 503 means it's still starting, which the next connect rides out.
 */
async function wakeGrid(reach: () => Promise<Reached>, fetchFn: FetchLike | undefined, signal: AbortSignal): Promise<void> {
  const r = await reach();
  if (r.kind !== 'grid') return;
  const f: FetchLike = fetchFn ?? ((url, init) => globalThis.fetch(url, init));
  const res = await f(`${r.base}/api/health`, { method: 'GET', headers: { accept: 'application/json', ...auth(r.token) }, signal });
  if (res.status === 401 || res.status === 403) throw new Error(`Signed out of ${r.name}: sign in to the grid again`);
}
