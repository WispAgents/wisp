// Writes are commands (plan §4.5, §4.6.5). A command declares its optimistic patch, or says
// `optimistic: 'none'` and names the control that shows it in flight (`pending`, design/feedback.md
// §How): the type has no third option, and `'none'` alone is a type error, so an action can't go
// without something on screen answering it.
// Running one: a UUIDv7 mid (the idempotency key), the patch goes on the pending overlay at once,
// the command is persisted, then sent to the peer that owns the id (origin routing, §7.2.1). The
// ack settles it once the peer's patches catch up; a reject rolls it back and calls `onError`
// (the toast). Offline, it waits and is resent after the next welcome with the same mid, so a
// flaky tunnel never runs it twice; and running the same command again while it is in flight
// returns the first run (#643).

import type { Devtools } from './devtools.ts';
import type { EntityReader, EntityWriter, PendingInfo } from './entities.ts';
import type { FeatureNeed } from './features.ts';
import { ownerOf, uuidv7 } from './ids.ts';
import type { EntityOps } from './ops.ts';
import type { Answer, Peers } from './peers.ts';
import type { Persist } from './persist.ts';
import { signal, untracked, type Readable } from './signals.ts';
import type { EntityKey, PeerId, Warn, WireError } from './types.ts';

interface CommandBase<A, R> {
  readonly id: string; // 'session.rename'
  /** the entity key (or a bare peer id) whose peer runs the command */
  readonly owner: (args: A) => string;
  /** the args as the peer's command takes them, when the UI's differ (an entity key → the bare id it knows). Additive. */
  readonly wire?: (args: A) => unknown;
  /** runs with the same key while one is in flight are that one run; default: id + args */
  readonly dedupe?: (args: A) => string;
  /** the peer must offer this, or the command fails at once with the reason */
  readonly feature?: FeatureNeed;
  /** a read whose caller handles a refusal (a startup read: an older peer without it is "none", not an error): it
   *  rejects to the caller and never reaches `onError`, so no toast (QA r2 phone #1). Additive. */
  readonly quiet?: boolean;
  /** its args hold a secret (a typed value, ADR-0187): never written to the outbox's storage, so a reload drops it unsent
   *  instead of keeping the value on disk, and never part of the default dedupe key (only the id is). Additive. */
  readonly secret?: boolean;
  /** phantom: the result type, for inference only */
  readonly __result?: R;
}

/** The result before the peer answers: a patch computed from what's on screen… */
interface Optimistic<A> {
  readonly optimistic: (base: EntityReader, args: A) => EntityOps;
  readonly pending?: undefined;
}

/** …or none, and the control that shows the command in flight (its pending state: a spinner in its
 * icon's place, the same width, no second press). What it names is for readers and the feedback
 * gate (qa/feedback.mjs): the control's data-part, or the words for it. */
interface Pending {
  readonly optimistic: 'none';
  readonly pending: string;
}

export type CommandDef<A, R = unknown> = CommandBase<A, R> & (Optimistic<A> | Pending);

export function defineCommand<A, R = unknown>(def: CommandDef<A, R>): CommandDef<A, R> {
  return def;
}

export class CommandError extends Error implements WireError {
  readonly code: string;
  readonly retry?: boolean;
  readonly reason?: string;
  constructor(e: WireError) {
    super(e.message);
    this.name = 'CommandError';
    this.code = e.code;
    if (e.retry !== undefined) this.retry = e.retry;
    if (e.reason !== undefined) this.reason = e.reason;
  }
}

/** What survives a reload: enough to show the overlay again and resend with the same mid. */
export interface PendingRecord {
  readonly mid: string;
  readonly cmd: string;
  readonly args: unknown;
  readonly peer: PeerId;
  readonly ops: EntityOps;
  readonly key: string;
  readonly at: number;
}

export interface PendingView {
  readonly mid: string;
  readonly cmd: string;
  readonly peer: PeerId;
  /** not sent yet: "waiting for <box> to wake" */
  readonly waiting: boolean;
}

export interface Commands {
  run<A, R>(def: CommandDef<A, R>, args: A): Promise<R>;
  /** loads commands persisted by an earlier run and hands them to their peers again, same mids */
  restore(): Promise<void>;
  pending(): Readable<readonly PendingView[]>;
  /** An Undo of a command its peer hasn't had yet (it's away: offline, asleep): the command is dropped, its patch
   *  comes off the screen and nothing is sent, so true. False once it went (or there's none): the caller sends the
   *  inverse instead. Its run's promise rejects quietly (`withdrawn`, no toast). Additive (IOS-26). */
  takeBack<A, R>(def: CommandDef<A, R>, args: A): boolean;
}

export interface CommandsOptions {
  reader: EntityReader;
  writer: EntityWriter;
  peers: Peers;
  persist?: Persist;
  devtools?: Devtools;
  /** `again` runs the same command with the same arguments once more (a refusal worth retrying: a timeout, a peer
   *  that was away); undefined for one restored from a past session */
  onError?: (err: CommandError, cmd: string, again?: () => void) => void;
  warn?: Warn;
  now?: () => number;
  /** peers that never sync: a command for one is refused (`no_computer`), never kept (ClientOptions.localOnly) */
  localOnly?: readonly PeerId[];
}

const NS = 'pending';

export function stableJson(v: unknown): string {
  if (Array.isArray(v)) return `[${v.map(stableJson).join(',')}]`;
  if (v && typeof v === 'object') {
    const o = v as Record<string, unknown>;
    return `{${Object.keys(o)
      .sort()
      .filter((k) => o[k] !== undefined)
      .map((k) => `${JSON.stringify(k)}:${stableJson(o[k])}`)
      .join(',')}}`;
  }
  return JSON.stringify(v) ?? 'null';
}

interface Waiter {
  resolve(v: unknown): void;
  reject(e: CommandError): void;
  readonly promise: Promise<unknown>;
}

// size-ok: a factory; its body is small closures over shared private state, each under the cap
export function createCommands(o: CommandsOptions): Commands {
  const now = o.now ?? Date.now;
  const warn = o.warn ?? (() => {});
  const records = new Map<string, PendingRecord>(); // by mid, in the order they ran
  const sent = new Set<string>();
  const waiters = new Map<string, Waiter>(); // by mid; restored commands have none
  const agains = new Map<string, () => void>(); // by mid: run it again, for the refusal's Try again
  const byKey = new Map<string, string>(); // dedupe key → mid
  const local = new Set<PeerId>(o.localOnly ?? []);
  const view = signal<readonly PendingView[]>([]);

  const refresh = (): void => view([...records.values()].map((r) => ({ mid: r.mid, cmd: r.cmd, peer: r.peer, waiting: !sent.has(r.mid) })));
  const save = (r: PendingRecord, value: PendingRecord | undefined): void => {
    o.persist?.write([{ ns: NS, key: r.mid, value }]).catch((err: unknown) => warn('pending command not persisted', String(err)));
  };

  /** the link sends it now if the peer is live, else after the next welcome, with the same mid */
  function send(r: PendingRecord): void {
    if (!o.peers.mutate(r.peer, { mid: r.mid, cmd: r.cmd, args: r.args })) warn(`command ${r.cmd} waits for ${r.peer}, which isn't added`);
  }

  function finish(mid: string): PendingRecord | undefined {
    const r = records.get(mid);
    if (!r) return undefined;
    records.delete(mid);
    sent.delete(mid);
    if (byKey.get(r.key) === mid) byKey.delete(r.key);
    save(r, undefined);
    refresh();
    return r;
  }

  /** the mids of quiet commands: their refusal is their caller's alone */
  const quiet = new Set<string>();
  function fail(cmd: string, err: CommandError, w?: Waiter, again?: () => void, silent = false): void {
    if (!silent) o.onError?.(err, cmd, again);
    w?.reject(err);
  }

  function answer(a: Answer): void {
    const r = finish(a.mid);
    if (!r) return; // not ours, or answered already (a resend's second answer)
    const w = waiters.get(a.mid);
    waiters.delete(a.mid);
    const again = agains.get(a.mid);
    agains.delete(a.mid);
    if (a.t === 'ack') {
      quiet.delete(a.mid);
      o.devtools?.record({ kind: 'ack', mid: a.mid, seq: a.seq });
      o.writer.settle(a.mid, a.seq);
      w?.resolve(a.result);
    } else {
      o.devtools?.record({ kind: 'reject', mid: a.mid, code: a.code, message: a.message });
      o.writer.dropPending(a.mid);
      fail(r.cmd, new CommandError({ code: a.code, message: a.message, ...(a.reason !== undefined && { reason: a.reason }) }), w, again, quiet.delete(a.mid));
    }
  }

  o.peers.onAnswer((_peer, a) => answer(a));
  o.peers.onRemoved?.((peer) => {
    for (const r of [...records.values()]) {
      if (r.peer !== peer) continue;
      finish(r.mid);
      const w = waiters.get(r.mid);
      waiters.delete(r.mid);
      agains.delete(r.mid);
      o.writer.dropPending(r.mid);
      fail(r.cmd, new CommandError({ code: 'unavailable', message: `peer ${peer} was removed` }), w, undefined, quiet.delete(r.mid));
    }
  });
  o.peers.onSent((peer, mid) => {
    if (!records.has(mid) || sent.has(mid)) return;
    sent.add(mid);
    o.devtools?.record({ kind: 'sent', mid, peer });
    refresh();
  });

  function deferred(): Waiter {
    let resolve: (v: unknown) => void = () => {};
    let reject: (e: CommandError) => void = () => {};
    const promise = new Promise<unknown>((res, rej) => {
      resolve = res;
      reject = rej;
    });
    // the rejection reaches onError (the toast) anyway: a caller that doesn't await isn't a crash
    promise.catch(() => {});
    return { resolve, reject, promise };
  }

  const api: Commands = {
    run<A, R>(def: CommandDef<A, R>, args: A): Promise<R> {
      const key = def.dedupe ? `${def.id}\u0000${def.dedupe(args)}` : def.secret ? `${def.id}\u0000${uuidv7(now())}` : `${def.id}\u0000${stableJson(args)}`;
      const running = byKey.get(key);
      const again = running === undefined ? undefined : waiters.get(running);
      if (again) return again.promise as Promise<R>;

      const peer = ownerOf(def.owner(args));
      const w = deferred();
      const gate = def.feature && untracked(o.peers.info(peer)) ? o.peers.hasFeature(peer, def.feature) : { ok: true as const };
      const rerun = (): void => void api.run(def, args).catch(() => {});
      // a peer that never syncs (a phone with no computer): nothing would ever send it (R1-04: a crew member made
      // with no computer sat in the outbox for good, shown as made)
      if (local.has(peer)) {
        fail(def.id, new CommandError({ code: 'no_computer', message: `${def.id} needs a computer: ${peer} never syncs` }), w, undefined, def.quiet === true);
        return w.promise as Promise<R>;
      }
      if (!gate.ok) {
        fail(def.id, new CommandError({ code: 'unavailable', message: gate.reason }), w, undefined, def.quiet === true);
        return w.promise as Promise<R>;
      }
      let ops: EntityOps;
      try {
        ops = def.optimistic === 'none' ? [] : def.optimistic(o.reader, args);
      } catch (err) {
        fail(def.id, new CommandError({ code: 'invalid', message: err instanceof Error ? err.message : String(err) }), w, undefined, def.quiet === true);
        return w.promise as Promise<R>;
      }
      const mid = uuidv7(now());
      const r: PendingRecord = { mid, cmd: def.id, args: def.wire ? def.wire(args) : args, peer, ops, key, at: now() };
      records.set(mid, r);
      waiters.set(mid, w);
      agains.set(mid, rerun);
      if (def.quiet) quiet.add(mid);
      byKey.set(key, mid);
      o.devtools?.record({ kind: 'command', mid, cmd: def.id, peer });
      o.writer.addPending(mid, peer, ops);
      if (!def.secret) save(r, r);
      refresh();
      send(r);
      return w.promise as Promise<R>;
    },
    async restore() {
      if (!o.persist) return;
      const saved = (await o.persist.entries(NS)).map(([, v]) => v as PendingRecord).sort((a, b) => a.at - b.at);
      for (const r of saved) {
        if (records.has(r.mid)) continue;
        if (local.has(r.peer)) {
          save(r, undefined); // kept by a run before this rule: it would never go
          continue;
        }
        records.set(r.mid, r);
        waiters.set(r.mid, deferred()); // so running it again joins it instead of sending twice
        byKey.set(r.key, r.mid);
        o.writer.addPending(r.mid, r.peer, r.ops);
        send(r);
      }
      refresh();
    },
    pending: () => () => view(),
    takeBack(def, args) {
      const key = def.dedupe ? `${def.id}\u0000${def.dedupe(args)}` : `${def.id}\u0000${stableJson(args)}`;
      const mid = byKey.get(key);
      if (mid === undefined || sent.has(mid)) return false;
      const r = finish(mid);
      if (!r) return false;
      o.peers.unmutate?.(r.peer, mid);
      o.writer.dropPending(mid);
      const w = waiters.get(mid);
      waiters.delete(mid);
      agains.delete(mid);
      quiet.delete(mid);
      fail(r.cmd, new CommandError({ code: 'withdrawn', message: `${r.cmd} was taken back before it was sent` }), w, undefined, true);
      return true;
    },
  };
  return api;
}

/**
 * The rows that show a command still waiting to send (ADR-0065 §4): its patch is on screen, its peer isn't online, and
 * no ack has come. A list row reads it for *Waiting to send* in its status column. `online` may read signals (the
 * peers' status), so in a memo the set follows them. Acked commands (settleAt) are sent, whatever the peer is now.
 */
export function waitingToSend(pending: readonly PendingInfo[], online: (peer: PeerId) => boolean): ReadonlySet<EntityKey> {
  const out = new Set<EntityKey>();
  const up = new Map<PeerId, boolean>();
  for (const p of pending) {
    if (p.settleAt !== undefined) continue;
    let on = up.get(p.peer);
    if (on === undefined) up.set(p.peer, (on = online(p.peer)));
    if (!on) for (const op of p.ops) out.add(op.id);
  }
  return out;
}
