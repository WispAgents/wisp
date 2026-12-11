// The entry: one client, its peers, every plugin UI, the shell. First paint comes from IndexedDB
// (@wisp/client start: rows, cursors, pending commands, drafts, the last place) before any peer
// answers; then each peer resumes from its cursor. The page's own wisp is a peer like any other;
// more come from Settings (the device's `shell.peers`).

import '@wisp/ui/styles';
import { createSignal } from 'solid-js';
import { browserHistory, computed, createClient, defineCommand, effect, httpTransport, indexedDBPersist, peerId, untracked, uuidv7, type PeerConfig, type PeerId } from '@wisp/client';
import { browserPlatform, commandErrorToast, createShell, keepWindow, loadPlatform, ownWindow, loadRemoteUiDefs, platformKind, type Platform, type RemoteUi } from '@wisp/shell';
import { createToaster, preloadControls } from '@wisp/ui';
import { shellSettingsUi } from '@wisp-plugin/shell-settings-ui';
import { inFront, startNotifier } from '@wisp-plugin/shell-home-ui';
import { pluginUis } from './plugins.ts';
import { registerWorker } from './worker.ts';
import { quietObserverLoop } from './observer-loop.ts';

performance.mark('wisp:boot');
quietObserverLoop(window);

function clientId(): string {
  try {
    const had = localStorage.getItem('wisp.client');
    if (had) return had;
    const id = uuidv7();
    localStorage.setItem('wisp.client', id);
    return id;
  } catch {
    return uuidv7();
  }
}

/** index.html's `<meta name="wisp-…">`: the page's own wisp names itself in wisp-peer (until it does, it's `local`);
 * vite.config.ts writes the commit the bundle was built from in wisp-build. */
const meta = (name: string, otherwise: string): string => document.querySelector<HTMLMetaElement>(`meta[name=wisp-${name}]`)?.content || otherwise;
const home = peerId(meta('peer', 'local'));
/** Everything after the platform: the client, the shell, the plugins, the peers. */
function start(platform: Platform): void {
  const toaster = createToaster();
  const client = createClient({
    clientId: clientId(),
    build: meta('build', 'dev'),
    home,
    width: window.innerWidth,
    persist: indexedDBPersist(indexedDB, IDBKeyRange),
    history: keepWindow(browserHistory(window)),
    // a task's or a pane's own window: `/` in the main window comes back where that one was, not here (ADR-0211)
    savePlace: !ownWindow(),
    dev: import.meta.env.DEV,
    onError: commandErrorToast(toaster),
  });
  const shell = createShell({ client, toaster, platform, home, window });
  // dev only: the QA gates drive the app's own state the way v1's capture drove its DOM (qa/parity.mjs)
  if (import.meta.env.DEV) (window as unknown as { __wispShell?: unknown }).__wispShell = shell;
  for (const { path, def } of pluginUis()) {
    if (!def) continue;
    try {
      shell.register(def);
    } catch (err) {
      client.devtools.record({ kind: 'warn', message: `${path}: ${String(err)}` }); // one bad plugin never stops the app
    }
  }
  // the task list's own code (a lazy part), fetched while the client starts rather than at the first render: the list's
  // skeleton gives way to its rows that much sooner (QA round 2 #12)
  for (const e of shell.context.extensions('shell.sidebar:list')()) {
    const pre = (e.def.component as { preload?: () => Promise<unknown> }).preload;
    if (pre) void pre().catch(() => undefined);
  }

  // ADR-0048: what your untrusted plugins show (their UI modules run in a sandboxed frame, drawn with the kit); read
  // once the home peer is there
  const pluginsUi = defineCommand<{ peer: PeerId }, RemoteUi[]>({ id: 'plugins.ui', owner: (a) => a.peer, wire: () => ({}), optimistic: 'none', pending: 'none: read at start' });
  function loadRemoteUis(): void {
    void shell.client
      .plugin('shell')
      .run(pluginsUi, { peer: home })
      .then(async (list) => {
        if (!Array.isArray(list) || list.length === 0) return;
        for (const def of await loadRemoteUiDefs(list)) {
          try {
            shell.register(def);
          } catch (err) {
            client.devtools.record({ kind: 'warn', message: `${def.id}: ${String(err)}` });
          }
        }
      })
      .catch(() => undefined);
  }

  // A task finishing or asking: a toast, and a system notification when wisp isn't in front (v1 notify.js)
  const homeClient = shell.pluginClient('wisp.shell-home');
  // after the first screen (ADR-0105): it watches tasks change state, nothing the first screen draws waits for it
  if (homeClient) shell.afterFirstScreen(() => void startNotifier({ client: homeClient, platform, toast: toaster, nav: shell.nav, focused: () => inFront(document) }));

  // the installed app's share sheet (manifest share_target → sw.ts → `/?shared=<id>`): its reader is its own module,
  // fetched after the first screen and only by a page opened with a share
  const sharedId = client.nav.takeShared?.();
  if (sharedId !== undefined) {
    shell.afterFirstScreen(
      () =>
        void import('./shared.ts')
          .then((m) =>
            m.readShared({
              id: sharedId,
              caches,
              stuff: () => shell.pluginClient('wisp.stuff'),
              attach: (files) => shell.context.prompts?.attach?.('launcher', files),
              say: (text) => void toaster.error(text),
            }),
          )
          .catch(() => undefined),
    );
  }

  // Settings: the frame (an overlay view) and its own panes, given what only the shell has (ADR-0003: inputs, no
  // private API): every plugin's panes, each with its plugin's client, and the translator. It has no default
  // definition, so the glob above skips it: registered here, after the others, so their panes are there.
  // the panes as a Solid signal fed by the registry: a pane registered later (an untrusted plugin's, ADR-0048) shows too
  type PaneEntry = { pane: ReturnType<ReturnType<typeof shell.settingsPanes>>[number]; client: NonNullable<ReturnType<typeof shell.pluginClient>> };
  const [paneEntries, setPaneEntries] = createSignal<readonly PaneEntry[]>([]);
  effect(() => {
    setPaneEntries(
      shell.settingsPanes()().flatMap((pane) => {
        const c = shell.pluginClient(pane.plugin);
        // a pane with an `if` only while it says so (Settings → Auto while Auto's switch is on, owner 2026-11-17)
        return c && (pane.if?.(c) ?? true) ? [{ pane, client: c }] : [];
      }),
    );
  });
  shell.register(
    shellSettingsUi({
      panes: paneEntries,
      t: (key, vars) => client.i18n.t(key, vars),
      phone: platform.phone,
      sideBySide: () => shell.nav().layout === 'split',
    }),
  );

  /** Other wisps this device reaches (Settings → Computers): { peer, name, base }. */
  function extraPeers(): PeerConfig[] {
    const list = untracked(client.settings.get('shell.peers'));
    if (!Array.isArray(list)) return [];
    const out: PeerConfig[] = [];
    for (const p of list) {
      if (typeof p !== 'object' || p === null || Array.isArray(p)) continue;
      const { peer, name, base } = p as Record<string, unknown>;
      if (typeof peer !== 'string' || typeof base !== 'string' || peer === home) continue;
      out.push({ peer: peerId(peer), name: typeof name === 'string' ? name : peer, transport: httpTransport({ base }) });
    }
    return out;
  }

  // start() reads IndexedDB (rows, cursors, drafts, the last place) and adds the peers; their hellos go
  // out on the next task. The shell renders right then: what's on disk paints before any peer answers,
  // and every view's subscription finds its peer already added (a watch on an unknown peer is dropped).
  /** A box the grid put to sleep: 503 `{"asleep": true}` (a box on its way up says `waking`, and is retried). */
  function boxAsleep(status: number, body: string): boolean {
    if (status !== 503) return false;
    try {
      const o: unknown = JSON.parse(body);
      return typeof o === 'object' && o !== null && (o as { asleep?: unknown }).asleep === true;
    } catch {
      return false;
    }
  }

  /** The machines this wisp keeps (another computer, a sandbox: wisp.machines' `machines_peer` rows) as peers of the
   * app, reached through this wisp (`/api/peer/<machine>`, its own link and token): their tasks show and open as ours.
   * One that goes is let go. */
  function followMachines(): void {
    const added = new Map<string, PeerId>();
    const rows = client.entities.list<{ id: string; body?: { peer?: string | null; name?: string } }>('machines_peer');
    effect(() => {
      const now = new Map<string, { peer: PeerId; name: string }>();
      for (const r of rows()) {
        const remote = r.body?.peer;
        const machine = String(r.id).slice(String(r.id).indexOf(':') + 1);
        // the machine's own id names it here (two boxes may both call themselves "this computer")
        if (remote && machine !== home) now.set(machine, { peer: peerId(machine), name: r.body?.name ?? machine });
      }
      for (const [machine, peer] of added) {
        if (now.get(machine)?.peer === peer) continue;
        client.removePeer(peer);
        added.delete(machine);
      }
      for (const [machine, p] of now) {
        if (added.has(machine)) continue;
        // a sleeping box (a sandbox, a cloud computer) answers its stream 503 `{"asleep": true}` through this wisp: it
        // shows asleep with Wake rather than offline and retried, and opening one of its tasks wakes it at once
        client.addPeer({ peer: p.peer, name: p.name, transport: httpTransport({ base: `/api/peer/${encodeURIComponent(machine)}`, asleep: boxAsleep }) });
        added.set(machine, p.peer);
      }
    });
  }

  void client.start([{ peer: home, name: '', transport: httpTransport({ base: '' }) }]).then(() => {
    for (const p of extraPeers()) client.addPeer(p);
    followMachines();
    loadRemoteUis();
    const root = document.getElementById('app');
    if (root) shell.render(root);
    performance.mark('wisp:painted');
    // ADR-0011, ADR-0105: the overlays' machines load apart from the first page; fetched once the first screen is drawn,
    // so a press finds them there and they never compete with it
    shell.afterFirstScreen(() => void preloadControls().catch(() => undefined));
  });

  // what's waiting (rows, drafts) is written before the page goes away; returning to the foreground or
  // regaining network checks and resumes offline or stale peer streams immediately
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden') void client.flush();
    else client.peers.resume();
  });
  window.addEventListener('online', () => client.peers.resume());
  platform.onResume(() => client.peers.resume());
  // the worker's listeners go with the client's scope; its stream coming back live asks the worker to look for a new build
  const homeLive = computed(() => client.peers.status(home)().kind === 'online');
  if (import.meta.env.PROD) client.scope.add(registerWorker(platform, toaster, (k) => client.i18n.t(k), { live: homeLive }));
}

// a browser's page carries only the browser's platform and starts at once; the apps' (Tauri's, Capacitor's code) come with
// an import of their own, from the app's own files (ADR-0105: the first screen loads what it draws)
if (platformKind(window) === 'browser') start(browserPlatform(window));
else void loadPlatform(window).then(start);
