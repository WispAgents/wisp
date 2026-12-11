// The client: the six kinds of state wired together (plan §4.6.2). The entity writer stays in
// here, held by the peer manager (sync) and the command runner; everything the app and plugins
// get reads. `plugin(id)` hands a plugin the same APIs a built-in uses, all owned by its scope, so
// switching it off drops its stores, views, strings, settings, machines and subscriptions.

import type { PeerHttp } from './transport.ts';
import { createCommands, type CommandDef, type CommandError, type Commands } from './commands.ts';
import { createStoreHost, type PluginStore, type StoreDecl } from './define-store.ts';
import { createDevtools, type Devtools } from './devtools.ts';
import { createDrafts, type Drafts } from './drafts.ts';
import { createEntityStore, type EntityReader } from './entities.ts';
import { keyOfId } from './ids.ts';
import { loadFirstPaint, loadPeerRows, persistEntities, restoreFirstPaint, restorePeer, type SavedPeer } from './first-paint.ts';
import { createI18n, type Catalogue, type I18n } from './i18n.ts';
import { interpret, type Machine, type MachineDef } from './machine.ts';
import { createNavigation, decodeNav, homed, type HistoryAdapter, type Navigation } from './nav-url.ts';
import type { Intent } from './nav.ts';
import { createPeers, type PeerConfig, type Peers } from './peers.ts';
import { memoryPersist, type Persist } from './persist.ts';
import { createScope, type Scope } from './scope.ts';
import { createSettings, type Settings, type TypedSettings } from './settings.ts';
import { signal, untracked, type Readable } from './signals.ts';
import type { Timers } from './clock.ts';
import type { Json, PeerId, SettingDecl, Warn } from './types.ts';
import type { Topic } from '@wisp/protocol';
import type { Vars } from './i18n.ts';
import { createTranscripts, type Transcript, type Transcripts } from './transcript.ts';
import { createViews, type ViewDecl, type ViewHandle, type ViewRegistry } from './views.ts';

export interface ClientOptions {
  clientId: string;
  build: string;
  /** this client's own wisp: where server-scoped settings live */
  home: PeerId;
  width: number;
  /** the width from which the window splits, asked at each resize (the phone apps: `phoneSplitAt` of its height).
   *  Additive (2026-12-06). */
  splitAt?: () => number;
  persist?: Persist;
  timers?: Timers;
  history?: HistoryAdapter;
  /** false: this window never saves its place as the one `/` comes back to (a task's or a pane's own window, ADR-0211:
   *  the main window reopens where it was, not on the task undocked). Additive (2026-12-12); default true. */
  savePlace?: boolean;
  dev?: boolean;
  warn?: Warn;
  /** a command was refused: show the toast */
  onError?: (err: CommandError, cmd: string, again?: () => void) => void;
  /** added 2026-12-05: peers that never sync (the phone app's `phone`, its home before it has a computer). A command
   *  for one is refused at once (`no_computer`) instead of waiting in the outbox for good; one an earlier run kept is
   *  dropped. */
  localOnly?: readonly PeerId[];
  /** added 2026-12-05: `'home'` (the phone app): only the home computer's rows are in memory. `start` reads only its
   *  saved rows; another computer's are read the first time something watches it; a computer that stops being home
   *  drops its rows once nothing watches them (`Peers.release`). Absent: every peer's (a desktop shows them merged). */
  rows?: 'home';
}

export interface PluginClient {
  readonly id: string;
  readonly scope: Scope;
  readonly entities: EntityReader;
  defineStore<T extends Json>(decl: StoreDecl<T>): PluginStore<T>;
  registerView<P extends Json>(decl: ViewDecl<P>): ViewHandle<P>;
  strings(catalogue: Catalogue): void;
  settings<const D extends readonly SettingDecl[]>(decls: D): TypedSettings<D>;
  machine<S extends string, E extends string, C>(def: MachineDef<S, E, C>, ctx: C, owner?: Scope): Machine<S, E>;
  run<A, R>(cmd: CommandDef<A, R>, args: A): Promise<R>;
  /** Commands.takeBack: an Undo of a command not sent yet drops it; false once it went. Additive (IOS-26). */
  takeBack?<A, R>(cmd: CommandDef<A, R>, args: A): boolean;
  navigate(intent: Intent): void;
  /** a task's events, tail first, paged backwards; owned by `owner` (the task view) */
  transcript<T = unknown>(peer: PeerId, sessionId: string, owner?: Scope): Transcript<T>;
  /** translates a key of any registered catalogue (the plugin's own, or the kit's) */
  t(key: string, vars?: Vars): string;
  /** keeps `topic` of `peer` live while `owner` lives (the plugin's scope by default); passive never wakes a box */
  watch(peer: PeerId, topic: Topic, owner?: Scope, opts?: { passive?: boolean }): void;
  /** the peers this client reaches: which are there, how each is, what each offers; `reconnect` (pull to refresh) is
   *  the one thing it may do to them, and it only skips a wait. Additive (2026-11-15). */
  readonly peers: Pick<Peers, 'list' | 'status' | 'info' | 'name' | 'hasFeature' | 'reconnect'>;
  /** a peer's own routes: raw uploads, event streams (a terminal). Everything else is a command. */
  http(peer: PeerId): PeerHttp;
  /** this client's own wisp (ClientOptions.home; the one setHome named last, read when asked) */
  readonly home: PeerId;
  /** added 2026-11-26 (additive): `home` as a signal, so what reads it inside a computed or effect follows setHome (the
   *  phone launching another computer without a reload); homeSetting reads it */
  readonly homeNow: Readable<PeerId>;
  /** kind 5: text and files being written, keyed (entity, field), kept across reloads (the composer's drafts) */
  readonly drafts: Drafts;
}

export interface Client {
  readonly scope: Scope;
  readonly entities: EntityReader;
  readonly peers: Omit<Peers, 'add' | 'remove'>;
  readonly nav: Navigation;
  readonly views: ViewRegistry;
  /** takeBack: additive (IOS-26), optional so a test's client needn't have it */
  readonly commands: Pick<Commands, 'run' | 'pending'> & Partial<Pick<Commands, 'takeBack'>>;
  readonly drafts: Drafts;
  readonly transcripts: Transcripts;
  readonly settings: Settings;
  readonly i18n: I18n;
  readonly devtools: Devtools;
  /** paints from disk, then connects to every peer */
  start(peers: readonly PeerConfig[]): Promise<void>;
  addPeer(cfg: PeerConfig): void;
  removePeer(peer: PeerId): void;
  plugin(id: string): PluginClient;
  /** writes what's waiting (rows, drafts) now: before the page hides */
  flush(): Promise<void>;
  /** added 2026-11-15 (additive, ADR-0065 step 8): this client's own wisp now (ClientOptions.home until setHome) */
  readonly home: Readable<PeerId>;
  /** added 2026-11-15 (additive): another peer becomes this client's own wisp (the phone app launching one of its
   *  computers): server-scoped settings and bare task ids in a URL follow it. Every peer stays as it is: none is
   *  added, removed or reconnected. A plugin client's `home` reads it when asked, so a screen reads it as it mounts. */
  setHome(peer: PeerId): void;
  dispose(): void;
}

// size-ok: a factory; its body is small closures over shared private state, each under the cap
export function createClient(o: ClientOptions): Client {
  const scope = createScope('client', o.timers);
  const devtools = createDevtools(() => scope.timers.now());
  const warn: Warn = (msg, data) => {
    devtools.record({ kind: 'warn', message: msg });
    o.warn?.(msg, data);
  };
  const persist = o.persist ?? memoryPersist();
  const { reader, writer } = createEntityStore(warn);
  const allPeers = createPeers({ scope, writer, clientId: o.clientId, build: o.build, warn, devtools });
  // rows: 'home': the peers whose saved rows aren't read yet; a watch on one reads them first (R1-06: a phone read and
  // synced every saved computer's rows at start, 740 tasks of one it never opened, ~40 s of CPU)
  const later = new Map<PeerId, SavedPeer | Promise<void>>();
  // computers that stopped being Current: their rows left memory (Peers.release) but not the disk; the next watch reads
  // them back so switching back paints at once. Into memory only, under the live link: its cursor stays, nothing counts
  // as loaded (the topics fetch fresh behind), and a row something else holds in memory now is newer and stays.
  const cold = new Set<PeerId>();
  const readLater = (peer: PeerId): Promise<void> | undefined => {
    const l = later.get(peer);
    if (l instanceof Promise) return l;
    if (l === undefined && !cold.has(peer)) return undefined;
    cold.delete(peer);
    const p = loadPeerRows(persist, peer).then(
      (rows) =>
        l === undefined
          ? writer.restore(peer, writer.cursor(peer), rows.filter((r) => writer.stored(r.e, r.key) === undefined), [])
          : restorePeer(writer, peer, l.link, rows),
      (err: unknown) => warn(`saved rows of ${peer} not read`, String(err)),
    );
    later.set(peer, p);
    void p.finally(() => later.delete(peer));
    return p;
  };
  const peers: Peers =
    o.rows === 'home'
      ? {
          ...allPeers,
          watch(peer, topic, owner, opts) {
            const reading = readLater(peer);
            if (!reading) return allPeers.watch(peer, topic, owner, opts);
            let gone = false;
            owner.add(() => (gone = true));
            void reading.then(() => gone || allPeers.watch(peer, topic, owner, opts));
          },
        }
      : allPeers;
  const commands = createCommands({ reader, writer, peers, persist, devtools, warn, now: () => scope.timers.now(), ...(o.onError && { onError: o.onError }), ...(o.localOnly && { localOnly: o.localOnly }) });
  const views = createViews();
  const transcripts = createTranscripts({ reader, writer, peers });
  const drafts = createDrafts({ scope, persist, warn });
  const home = signal<PeerId>(o.home);
  const homeNow = (): PeerId => home();
  const settings = createSettings({ reader, commands, home: homeNow, persist, warn });
  const i18n = createI18n({ dev: o.dev === true, warn });
  const stores = createStoreHost({ persist, warn });
  /** one client per plugin while its scope lives (pluginClient) */
  const plugins = new Map<string, PluginClient>();
  // the last place, saved after the press that moved there: an IndexedDB transaction started inside every open and J/K
  // step was part of its frame (perf r2 #5); steps in a row save once, the last
  let navToSave: string | undefined;
  const writeNav = (): Promise<void> => {
    const value = navToSave;
    navToSave = undefined;
    return value === undefined ? Promise.resolve() : persist.write([{ ns: 'nav', key: 'last', value }]).catch(() => {});
  };
  const saveNav = (url: string): void => {
    if (o.savePlace === false) return;
    const first = navToSave === undefined;
    navToSave = url;
    if (first) scope.timeout(0, () => void writeNav());
  };
  // a task opened by the bare id its list row carries resolves to its entity key (whichever peer has it)
  const taskKey = (id: string): string | undefined => keyOfId(untracked(reader.keys('session')), id);
  const nav = createNavigation({ scope, width: o.width, ...(o.splitAt && { splitAt: o.splitAt }), views, warn, onChange: saveNav, home: homeNow, taskKey, ...(o.history && { history: o.history }) });
  const readPeers: PluginClient['peers'] = { list: peers.list, status: peers.status, info: peers.info, name: peers.name, hasFeature: peers.hasFeature, reconnect: peers.reconnect };
  const rows = persistEntities({ writer, persist, scope, warn, linkOf: (p) => peers.save(p) });

  const client: Client = {
    scope,
    entities: reader,
    peers,
    nav,
    views,
    commands,
    drafts,
    transcripts,
    settings,
    i18n,
    devtools,
    async start(list) {
      // every read the first paint needs at once (they're independent), applied in the order they were before: the rows,
      // then the place they make sense of (nothing renders until start returns)
      const only = o.rows === 'home' ? untracked(home) : undefined;
      const [saved, , last] = await Promise.all([loadFirstPaint(persist, only === undefined ? undefined : (p) => p === only), Promise.all([drafts.load(), settings.load()]), persist.get('nav', 'last')]);
      restoreFirstPaint(writer, saved);
      for (const [peer, s] of saved) if (s.later) later.set(peer, s);
      // plugins registered their views by now, so the URL may name one; when it says nothing
      // (`/`), the app goes back where it was
      const url = o.history?.read() ?? '/';
      // the last place, never what was open over it (Settings, a dialog): `/` comes back as a reload does (audit A F31;
      // the shell's overlays-on-load rule); a URL that names an overlay keeps it
      const back = url === '/' && typeof last === 'string';
      const to = decodeNav(back ? last : url);
      nav.navigate({ t: 'restore', to: homed(back ? { ...to, overlays: [] } : to, untracked(home)) });
      for (const cfg of list) {
        const link = saved.get(cfg.peer)?.link;
        peers.add(link && !cfg.saved ? { ...cfg, saved: link } : cfg);
      }
      await commands.restore();
    },
    addPeer: (cfg) => peers.add(cfg),
    removePeer: (peer) => peers.remove(peer),
    plugin: (id) => pluginClient(id),
    async flush() {
      await Promise.all([rows.flush(), drafts.flush(), writeNav()]);
    },
    home: () => home(),
    setHome: (peer) => {
      const was = untracked(home);
      if (was === peer) return;
      home(peer);
      // rows: 'home': the computer that was Current shows nothing once nothing watches it (R1-05)
      if (o.rows === 'home') {
        allPeers.release?.(was);
        if (!later.has(was)) cold.add(was);
      }
    },
    dispose: () => scope.dispose(),
  };

  // One client per plugin while its scope lives: a plugin's settings, stores and caches keyed by its client are made
  // once however many times it's asked for (a second client re-declared its settings and threw). Switched off (its
  // scope disposed), the next ask makes a fresh one.
  function pluginClient(id: string): PluginClient {
    const had = plugins.get(id);
    if (had) return had;
    const made = makePluginClient(id);
    plugins.set(id, made);
    made.scope.add(() => {
      if (plugins.get(id) === made) plugins.delete(id);
    });
    return made;
  }

  function makePluginClient(id: string): PluginClient {
    const ps = scope.child(`plugin:${id}`);
    return {
      id,
      scope: ps,
      entities: reader,
      defineStore: (decl) => stores.define(id, ps, decl),
      registerView: (decl) => {
        if (!decl.id.startsWith(`${id}.`)) throw new Error(`${id} can't register the view ${decl.id}`);
        return views.register(ps, decl);
      },
      strings: (catalogue) => i18n.register(id, catalogue, ps),
      settings: (decls) => settings.register(id, ps, decls),
      machine(def, ctx, owner = ps) {
        const m = interpret(def, owner, ctx, {
          warn,
          onTransition: (machine, from, via, to) => devtools.record({ kind: 'transition', machine, from, via, to }),
        });
        owner.add(devtools.machine(def.id, m.state));
        return m;
      },
      run: (cmd, args) => commands.run(cmd, args),
      takeBack: (cmd, args) => commands.takeBack(cmd, args),
      navigate: (intent) => nav.navigate(intent),
      transcript: (peer, sessionId, owner = ps) => transcripts.open(peer, sessionId, owner),
      t: (key, vars) => i18n.t(key, vars),
      watch: (peer, topic, owner = ps, opts) => peers.watch(peer, topic, owner, opts),
      peers: readPeers,
      http: (peer) => peers.http(peer),
      get home() {
        return untracked(home);
      },
      homeNow: homeNow,
      drafts,
    };
  }

  return client;
}
