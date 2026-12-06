// R2-02 (ADR-0178): a cloud computer has no push on the phone yet, and Android freezes an app a minute after it leaves
// the screen, so a task that ended while you were away told you nothing. While the computer you have open has a task
// still to be heard from (running, asking, waiting on an approval: the notifier's `onWatching`), the native side keeps
// the app alive with its foreground service, whose notification says so in true words (*Watching 1 task on Your cloud
// wisp*); the page keeps its event stream and posts the finish / ask notification itself. None left: the service goes,
// a few seconds after, so the last one's notification is out first and no notification sits there for an idle box.
// And the first time you start a task, the phone asks for notifications, with a line saying why; a no is kept.
import { effect, untracked, type PendingView, type Readable } from '@wisp/client';
import type { Permission } from '@wisp/shell/platform';
import type { StorageLike } from './migrate.ts';

type T = (key: string, vars?: Readonly<Record<string, string | number>>) => string;

/** how long the service stays after the last watched task ended */
export const STOP_AFTER_MS = 3_000;

export interface PhoneWatchDeps {
  /** the native side's watchTasks: words to hold the app with, '' to let go */
  readonly watch: (title: string, text: string) => Promise<unknown>;
  /** what the phone calls the computer open now; '' while that isn't known */
  readonly name: () => string;
  readonly t: T;
  readonly timeout: (ms: number, fn: () => void) => () => void;
}

export interface PhoneWatch {
  /** the notifier's `onWatching`: hold the app while n > 0, in words that say how many on which computer */
  readonly set: (n: number) => void;
  /** the computer's name may have changed (its peer added or renamed): the words follow */
  readonly refresh: () => void;
}

export function phoneWatch(d: PhoneWatchDeps): PhoneWatch {
  let sent = ''; // the title the native side has ('' : none)
  let n = 0;
  let cancel: (() => void) | undefined;
  const send = (title: string, text: string): void => {
    if (title === sent) return;
    sent = title;
    void d.watch(title, text).catch(() => {
      sent = ''; // an app without it (iOS today): nothing held, nothing to undo
    });
  };
  const words = (): void => {
    const name = d.name(); // '' while it isn't known: no id in its place
    const one = n === 1;
    send(d.t(name ? (one ? 'phone.watch.one' : 'phone.watch.many') : one ? 'phone.watch.oneHere' : 'phone.watch.manyHere', { n, name }), d.t(one ? 'phone.watch.text' : 'phone.watch.textMany'));
  };
  return {
    set(next) {
      n = next;
      cancel?.();
      cancel = undefined;
      if (n > 0) return words();
      if (sent) cancel = d.timeout(STOP_AFTER_MS, () => send('', ''));
    },
    refresh() {
      if (n > 0) words();
    },
  };
}

/** asked once on this phone: a no stays a no (Settings → Notifications can still turn it on) */
export const ASKED_NOTIFY = 'wisp.phone.notifyAsked';

export interface AskNotifyDeps {
  readonly permission: () => Promise<Permission>;
  readonly request: () => Promise<Permission>;
  /** the one line saying why, shown as the system asks */
  readonly why: () => void;
  /** Settings → Notifications' switch: its value now (unset: undefined), and turning it on */
  readonly setting: () => unknown;
  readonly turnOn: () => void;
  readonly storage: StorageLike | undefined;
}

/**
 * For `onNewTask`: the first task you start, the phone asks (it was only ever asked in Settings →
 * Notifications, so nobody heard of a finished task). Asked once; a refusal, a switch you turned off, or a system block
 * is respected. Allowed: the switch goes on, unless you turned it off yourself.
 */
export function askNotifyOnce(d: AskNotifyDeps): () => Promise<void> {
  let busy = false;
  return async () => {
    if (busy || d.storage?.getItem(ASKED_NOTIFY)) return;
    busy = true;
    try {
      const v = d.setting();
      if (v === 'off' || v === false) return void d.storage?.setItem(ASKED_NOTIFY, '1'); // you said no in Settings
      let p = await d.permission();
      if (p === 'unsupported' || p === 'denied') return void d.storage?.setItem(ASKED_NOTIFY, '1');
      if (p === 'prompt') {
        d.storage?.setItem(ASKED_NOTIFY, '1');
        d.why();
        p = await d.request().catch(() => 'denied' as const);
      }
      d.storage?.setItem(ASKED_NOTIFY, '1');
      if (p === 'granted' && v !== 'on' && v !== true) d.turnOn();
    } finally {
      busy = false;
    }
  };
}

/** Calls `fn` each time a New task (`runtime.create`) is sent from this phone: one that wasn't pending as it started
 *  following (a command an earlier run left pending isn't a new send). Returns the stop. */
export function onNewTask(pending: Readable<readonly PendingView[]>, fn: () => void): () => void {
  const seen = new Set(untracked(pending).map((p) => p.mid));
  return effect(() => {
    for (const p of pending()) {
      if (seen.has(p.mid)) continue;
      seen.add(p.mid);
      if (p.cmd === 'runtime.create') untracked(fn);
    }
  });
}
