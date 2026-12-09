// The phone app (ADR-0065 step 8): bootPhone's client and peers, the shell on the launched computer with the platform
// look, every plugin's UI and the app's own Computers destination. Launching another computer runs the shell again on
// it (what's mounted read the old home); the client, and with it every peer's connection, rows and pending commands,
// stays. No app CSS: the shell sets `data-platform` and the kit draws Material 3 or HIG.
import { signal, untracked, type Client, type FetchLike, type PeerId, type Readable, type Scope, type WritableSignal } from '@wisp/client';
import { commandErrorToast, createShell, type ComputerGroup, type PluginUiDef, type Shell } from '@wisp/shell';
import type { Platform, SecureStore } from '@wisp/shell/platform';
import { createToaster, type Toaster } from '@wisp/ui';
import { PLUGIN, type CapacitorLike, type Computer, type NativeBridge } from './bridge.ts';
import { bootPhone, type PhoneWindow } from './boot.ts';
import { createLauncher, tasksReady, type Launcher } from './launch.ts';
import { phoneUi } from './ui/index.tsx';
import { followStayConnected, type StayConnected } from './stay.ts';
import { followSshSwitch, type SshSwitch } from './ssh-switch.ts';
import { loadAccounts, sleepOn, tokenKey } from './cloud.ts';
import { computerGroups } from './computer-groups.ts';
import { peerMap, sandboxesOf } from './peers.ts';
import type { StorageLike } from './migrate.ts';
import type { CloudDeps } from './ui/Cloud.tsx';
import type { ShareWindow } from './share-in.ts';
import { followPush, pairPush, phonePush, unpairPush, type PushState } from './push.ts';

/** Android's share sheet into New task (share-in.ts): its own module, loaded only where the bridge has it. */
const shareIn = (): Promise<typeof import('./share-in.ts')> => import('./share-in.ts');

export interface PhoneAppOptions {
  build: string;
  root: HTMLElement;
  window?: PhoneWindow;
  /** the native side (tests and the preview pass a fake) */
  bridge?: NativeBridge;
  /** every plugin's UI, in registration order */
  plugins: () => readonly { readonly path: string; readonly def: PluginUiDef | undefined }[];
  /** what the entry adds to each shell it runs (Settings' frame, the notifier); returns how to stop it */
  extend?: (shell: Shell, toaster: Toaster, platform: Platform) => (() => void) | void;
  dev?: boolean;
  /** what the first render waits for (the look's stylesheet and frame), loading meanwhile with the native side's and
   *  IndexedDB's answers rather than before them */
  beforeRender?: Promise<unknown>;
  /** wisp Cloud's network and sealed store; default: the WebView's fetch and the platform's SecureStore (the preview
   *  passes a mock grid and an in-memory store) */
  cloud?: { readonly fetch?: FetchLike; readonly secure?: SecureStore };
}

/** wisp Cloud on the Computers screen: the platform's browser, sealed store and resume, the client's timers. */
export function cloudDeps(client: Client, platform: Platform, storage: StorageLike | undefined, o: PhoneAppOptions['cloud'] = {}): CloudDeps {
  const mem = new Map<string, string>(); // no web storage: the accounts last as long as the app
  const look = platform.kind === 'ios' ? 'ios' : 'android';
  return {
    look,
    fetch: o.fetch ?? ((url, init) => globalThis.fetch(url, init)),
    secure: o.secure ?? platform.secureStore,
    storage: storage ?? { getItem: (k) => mem.get(k) ?? null, setItem: (k, v) => void mem.set(k, v) },
    sleep: sleepOn(client.scope.timers),
    now: () => client.scope.timers.now(),
    openInApp: (url) => platform.openInApp(url),
    // the Android app's own (WispSshPlugin.closeInApp, listed only where the native side has it)
    closeInApp: () => void (globalThis as { Capacitor?: CapacitorLike }).Capacitor?.Plugins?.[PLUGIN]?.['closeInApp']?.({})?.catch(() => undefined),
    openExternal: (url) => platform.openExternal(url),
    onResume: (fn) => platform.onResume(fn),
    copy: (text) => platform.copy(text),
    deviceName: look === 'ios' ? 'iPhone (wisp app)' : 'Phone (wisp app)',
  };
}

export interface PhoneApp {
  readonly client: Client;
  readonly platform: Platform;
  readonly launcher: Launcher;
  /** the shell running now (another one after each switch) */
  shell(): Shell;
  /** registers and pairs for push now (notifications were just allowed); nothing where the app has no push */
  pushNow(): void;
}

export async function startPhoneApp(o: PhoneAppOptions): Promise<PhoneApp> {
  const w = o.window ?? (globalThis as unknown as PhoneWindow);
  const toaster = createToaster();
  let shell: Shell | undefined;
  let stopExtend: (() => void) | void;
  let launcher: Launcher | undefined;
  let stay: StayConnected | undefined;
  let sshSwitch: SshSwitch | undefined;
  let readyScope: Scope | undefined; // the shell's Tasks gate (tasksReady), made again with it
  let ready: Readable<boolean> | undefined;
  let known: readonly Computer[] | undefined; // the native side's last list (Computers draws with it at once)

  const make = (client: Client, platform: Platform, bridge: NativeBridge): Shell => {
    readyScope?.dispose();
    readyScope = client.scope.child('tasks-ready');
    ready = launcher ? tasksReady({ client }) : undefined;
    // *Show tasks from* in the Computers screen's groups (an account's computers, Over SSH), again on each change
    const cloud = cloudDeps(client, platform, w.localStorage, o.cloud);
    const groups = signal<readonly ComputerGroup[]>([]);
    const regroup = (): void =>
      void bridge.list().then(
        (l) => {
          known = l;
          groups(computerGroups(l, loadAccounts(cloud.storage), peerMap(l), (k) => client.i18n.t(k)));
        },
        () => undefined,
      );
    regroup();
    readyScope.add(bridge.onComputers(regroup));
    const s = createShell({
      client,
      toaster,
      platform,
      home: client.home(),
      window: w as unknown as Parameters<typeof createShell>[0]['window'],
      ...(ready && { tasksReady: ready }),
      computerGroups: groups,
      watchOnlyHome: true,
      // the sandboxes the Current computer keeps: a `/sandbox` task started here runs on its own peer (ADR-0192)
      watchWithHome: (home) => sandboxesOf(client, home),
      // *Show tasks from* a computer opens it, as its row in Computers does: Current (and the list with it) moves once it
      // connects, the bar says it's opening meanwhile (R2-05)
      ...(launcher && {
        openComputer: (peer: string) => {
          const c = known && [...peerMap(known)].find(([, p]) => p === peer);
          if (c) launcher?.launch({ id: c[0], peer: peer as PeerId }, () => s.context.computerFilter?.set(peer));
        },
        computerOpening: launcher.pending,
      }),
    });
    for (const { path, def } of o.plugins()) {
      if (!def) continue;
      try {
        s.register(def);
      } catch (err) {
        client.devtools.record({ kind: 'warn', message: `${path}: ${String(err)}` }); // one bad plugin never stops the app
      }
    }
    if (launcher) {
      const scan = platform.scanCode?.bind(platform);
      // opening a computer narrows the Tasks list to it (a device setting, so the shell run again on it reads it)
      const narrow = (peer: string): void => s.context.computerFilter?.set(peer);
      s.register(phoneUi({ bridge, launcher, toast: toaster, newId: () => crypto.randomUUID(), cloud, narrow, known: () => known, ...(scan && { scan }), ...(stay && { stay }), ...(sshSwitch && { sshSwitch }), copy: (text) => platform.copy(text) }));
    }
    stopExtend = o.extend?.(s, toaster, platform);
    // what Android's share sheet sent: New task on this shell's computer, once it can take tasks
    const sw = w as unknown as ShareWindow;
    const scope = readyScope;
    if (scope && typeof sw.wispAndroid?.takeShare === 'function') {
      void shareIn().then((m) =>
        m.followShares({
          window: sw,
          ...(ready && { ready }),
          stuff: () => s.pluginClient('wisp.stuff'),
          attach: (files) => s.context.prompts?.attach?.('launcher', files),
          say: (text, tone) => void (tone === 'bad' ? toaster.error(text) : toaster.show(text)),
          t: (k, vars) => client.i18n.t(k, vars),
          scope,
        }),
      );
    }
    return s;
  };

  let stopRender: (() => void) | undefined;
  // whether push carries the notes (push.ts), read by Settings → Notifications through the platform
  const pushState = signal<PushState>('none');
  const phone = await bootPhone({
    platform: { pushReady: () => pushState() === 'on' },
    build: o.build,
    window: w,
    ...(o.bridge && { bridge: o.bridge }),
    client: { onError: commandErrorToast(toaster), ...(o.dev !== undefined && { dev: o.dev }) },
    tasksReady: () => (ready ? untracked(ready) : true),
    createShell: (client, platform, bridge) => {
      // Stay connected follows the saved computers (ON for SSH without push) for as long as the client lives; an app
      // with no SSH (the iPhone's) has nothing to keep connected, so no switch (IOS-04)
      if (bridge.ssh !== false) stay = followStayConnected(bridge, w.localStorage, client.scope);
      // where SSH is opt-in (the iPhone app's, ADR-0179 §3): *SSH computers on this phone*, read from the native side
      if (bridge.sshSwitch) sshSwitch = followSshSwitch(bridge, client.scope);
      launcher = createLauncher({
        client,
        storage: w.localStorage,
        scope: client.scope,
        // it couldn't be reached: said, as its row says it (R3-07)
        failed: (peer) => void toaster.error(client.i18n.t('phone.computer.unreachable', { name: client.peers.name(peer) })),
        // after the press that launched it has finished: the old shell isn't torn down under its own handler
        onSwitch: () =>
          queueMicrotask(() => {
            stopRender?.();
            stopExtend?.();
            shell?.dispose();
            shell = make(client, platform, bridge);
            stopRender = shell.render(o.root);
          }),
      });
      shell = make(client, platform, bridge);
    },
  });
  if (!shell || !launcher) throw new Error('the phone app’s shell was not made');
  await o.beforeRender;
  stopRender = shell.render(o.root);
  const current = (): Shell => {
    if (!shell) throw new Error('no shell');
    return shell;
  };
  // the next shell's effects and listeners go with the client
  phone.client.scope.add(() => {
    stopRender?.();
    stopExtend?.();
  });
  const pushNow = startPush(phone.client, phone.platform, w, o.cloud, pushState);
  return { client: phone.client, platform: phone.platform, launcher, shell: current, pushNow };
}

/** The iPhone's push (push.ts, ADR-0180): WispSsh.pushToken where the native side has it, the first signed-in wisp
 *  Cloud account's grid as the relay, `push.pair` / `push.unpair` on each computer. → registers now. */
function startPush(client: Client, platform: Platform, w: PhoneWindow, o: PhoneAppOptions['cloud'], state: WritableSignal<PushState>): () => void {
  const native = (w as { Capacitor?: CapacitorLike }).Capacitor?.Plugins?.[PLUGIN]?.['pushToken'];
  const cloud = cloudDeps(client, platform, w.localStorage, o);
  const push = phonePush({
    ...(native && { native: () => native({}) }),
    account: async () => {
      for (const a of loadAccounts(cloud.storage)) {
        if (a.signedOut) continue;
        const token = await cloud.secure?.get(tokenKey(a.key)).catch(() => null);
        if (token) return { grid: a.grid, token };
      }
      return undefined;
    },
    fetch: cloud.fetch,
    storage: cloud.storage,
    pair: (peer, a) => client.commands.run(pairPush, { peer, ...a }),
    // gone there already (unpaired from Settings, or the relay said the token was gone): as good as unpaired
    unpair: (peer, id) => client.commands.run(unpairPush, { peer, id }).catch((e: unknown) => ((e as { code?: string }).code === 'not_found' ? undefined : Promise.reject(e))),
    device: 'iPhone',
    state,
  });
  return native ? followPush(client, platform, push) : () => {};
}
