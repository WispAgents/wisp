// The phone app's bundle (ADR-0065 step 8), apart from the browser's (apps/web): `vite build` here writes dist/, which
// the Capacitor apps ship. Every plugin's UI, Settings' frame and the notifier, as the browser entry has them, on the
// shell the launched computer runs. Outside the apps (`npm run dev` here) a stand-in native side and the dev
// server's mock peers stand in for the computers.
import '@wisp/ui/styles';
// the Computers and sign-in screens' kit parts (segmented rows, the first screen's choices, the device code): only here
import '@wisp/ui/styles/computers';
import { createSignal } from 'solid-js';
import { effect, untracked } from '@wisp/client';
import type { Shell } from '@wisp/shell';
import type { Platform } from '@wisp/shell/platform';
import { loadPlatformStyles, type Toaster } from '@wisp/ui';
import { shellSettingsUi } from '@wisp-plugin/shell-settings-ui';
import { inFront, startNotifier } from '@wisp-plugin/shell-home-ui';
import { onPhone, type PhoneWindow } from './boot.ts';
import { startPhoneApp } from './app.tsx';
import { followBars } from './bars.ts';
import { followFocus, followKeyboard } from './keyboard.ts';
import type { NativeBridge } from './bridge.ts';
import { pluginUis as plugins } from './plugins.ts';
import { askNotifyOnce, onNewTask, phoneWatch, type PhoneWatch } from './watch.ts';

/** packages/shell's settings-decls.ts: the phone's notifications, on by default */
const PHONE_NOTIFY = 'shell.notify.phone';

type WatchFn = (a: { title: string; text: string }) => Promise<unknown>;
let watching: PhoneWatch | undefined;
/** the app's push (app.tsx startPush): registered and paired as soon as notifications are first allowed */
let pushNow: (() => void) | undefined;


/** Settings (an overlay view, with every plugin's panes) and the notifier, on each shell the app runs. */
function extend(shell: Shell, toaster: Toaster, platform: Platform): () => void {
  type PaneEntry = { pane: ReturnType<ReturnType<typeof shell.settingsPanes>>[number]; client: NonNullable<ReturnType<typeof shell.pluginClient>> };
  const [paneEntries, setPaneEntries] = createSignal<readonly PaneEntry[]>([]);
  const stopPanes = effect(() => {
    setPaneEntries(
      shell.settingsPanes()().flatMap((pane) => {
        const c = shell.pluginClient(pane.plugin);
        return c ? [{ pane, client: c }] : [];
      }),
    );
  });
  // the phone apps' Settings: the platform's pages, without the keyboard-only pane (frame.tsx offeredPanes)
  shell.register(shellSettingsUi({ panes: paneEntries, t: (key, vars) => shell.client.i18n.t(key, vars), phone: platform.phone }));
  const home = shell.pluginClient('wisp.shell-home');
  // the native side keeps the app alive while a task on this computer is still to be heard from, and the first task you
  // start asks for notifications (R2-02, ADR-0178); listed by exposePlugins only where the Android app has it
  const t = (key: string, vars?: Readonly<Record<string, string | number>>): string => shell.client.i18n.t(key, vars);
  const watchFn = (window as { Capacitor?: { Plugins?: Record<string, Record<string, unknown> | undefined> } }).Capacitor?.Plugins?.['WispSsh']?.['watchTasks'] as WatchFn | undefined;
  // one for the app, not one per shell: a switch stops the old computer's notifier (0) and starts the new one's, and the
  // old one's delayed stop must not let go of what the new one holds
  const onWatching = watchFn
    ? (watching ??= phoneWatch({
        watch: (title, text) => watchFn({ title, text }),
        name: () => {
          const home = untracked(shell.client.home);
          const name = shell.client.peers.name(home);
          return name === home ? '' : name; // peers.name falls back to the bare id
        },
        t,
        timeout: (ms, fn) => shell.client.scope.timeout(ms, fn),
      }))
    : undefined;
  // this phone's own switch (Settings → Notifications), not the computer's desktop one: that is off until someone turns
  // it on there, so the phone never posted a note for a task started anywhere but here
  const phoneNotify = shell.client.settings.get(PHONE_NOTIFY);
  const askOnce =
    home && platform.phone
      ? askNotifyOnce({
          permission: () => platform.notifyPermission(),
          request: () => platform.requestNotify().then((p) => (p === 'granted' && pushNow?.(), p)),
          why: () => toaster.show(t('phone.notify.why')),
          setting: () => untracked(phoneNotify),
          turnOn: () => void shell.client.settings.set(PHONE_NOTIFY, true).catch(() => undefined),
          storage: globalThis.localStorage,
        })
      : undefined;
  const stopAsk = askOnce ? onNewTask(shell.client.commands.pending(), () => void askOnce()) : undefined;
  const stopNotify = home ? startNotifier({ client: home, platform, toast: toaster, nav: shell.nav, focused: () => inFront(document), onScreen: () => document.visibilityState === 'visible', enabled: () => untracked(phoneNotify) === true, ...(onWatching && { onWatching: onWatching.set }) }) : undefined;
  // the computer's peer added or renamed after the count came: its name in the words (they read its id at first)
  const stopWords = onWatching ? effect(() => (shell.client.peers.list()(), untracked(() => onWatching.refresh()))) : undefined;
  return () => {
    stopPanes();
    stopNotify?.();
    stopAsk?.();
    stopWords?.();
  };
}

async function main(): Promise<void> {
  const root = document.getElementById('app');
  if (!root) return;
  const w = window as unknown as PhoneWindow & { Capacitor?: { getPlatform?(): string } };
  let bridge: NativeBridge | undefined;
  let cloud: Parameters<typeof startPhoneApp>[0]['cloud'];
  if (import.meta.env.DEV && !onPhone(w)) {
    // a desktop browser: the stand-in native side (dev only; a production build outside the apps has no computers)
    const { previewBridge, previewLook } = await import('../dev/preview-bridge.ts');
    const look = previewLook(location.search);
    (window as unknown as { Capacitor: { getPlatform(): string } }).Capacitor = { getPlatform: () => look };
    bridge = previewBridge(location.origin, location.search);
    // a stand-in wisp Grid and sealed store for wisp Cloud's sign-in (step 14)
    const { previewGrid } = await import('../dev/preview-grid.ts');
    cloud = previewGrid(location.search, localStorage);
  }
  // the look's stylesheet and the phone frame before the first render, so nothing pops in (the shell asks for them too);
  // they load while the native side lists the computers and IndexedDB reads the last run, not before
  const beforeRender = loadPlatformStyles(w.Capacitor?.getPlatform?.() === 'ios' ? 'ios' : 'android').catch(() => undefined);
  const app = await startPhoneApp({ build: __WISP_BUILD__, root, plugins, extend, dev: import.meta.env.DEV, beforeRender, ...(bridge && { bridge }), ...(cloud && { cloud }) });
  pushNow = app.pushNow;
  // Android keeps its launch screen over the app until the first screen is drawn (MainActivity.painted): two frames
  // after the render, the bars' lazy parts in. Not wisp:first-screen, which waits on the home computer's list from the
  // network: the screen is drawn from what's on the phone well before that.
  const painted = (window as { wispAndroid?: { painted?: () => void } }).wispAndroid?.painted;
  if (painted) requestAnimationFrame(() => requestAnimationFrame(() => painted.call((window as { wispAndroid?: object }).wispAndroid)));
  // the iPhone app: the same, through WebKit's message handler (ViewController's launch cover, IOS-28)
  const iosPainted = (window as { webkit?: { messageHandlers?: { wispPainted?: { postMessage: (v: unknown) => void } } } }).webkit?.messageHandlers?.wispPainted;
  if (iosPainted) requestAnimationFrame(() => requestAnimationFrame(() => iosPainted.postMessage(true)));
  // the system bars and the window behind the page follow wisp's theme (R1-17); exposePlugins listed it where the app has it
  const bars = (w.Capacitor as { Plugins?: Record<string, Record<string, ((a: object) => Promise<unknown>) | undefined> | undefined> } | undefined)?.Plugins?.['WispSsh']?.['systemBars'];
  if (bars) followBars(window, (b) => void bars(b).catch(() => undefined));
  // a field focused for you (New task's prompt) brings the keyboard up (R1-15)
  const android = (window as { wispAndroid?: { keyboard?: () => void } }).wispAndroid;
  if (android?.keyboard) followFocus(document, () => android.keyboard?.call(android));
  // the keyboard's up: a dialog hides the bottom bar only then (android.css)
  if (android) followKeyboard(window, (up) => document.body.toggleAttribute('data-keyboard', up));
  // bootPhone writes what's waiting when the app is hidden
  if (import.meta.env.DEV) (window as unknown as { __wispPhone?: unknown }).__wispPhone = app;
}

void main();
