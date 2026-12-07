// The platform module's look plumbing (ADR-0065 §5): the shell sets data-platform from platform.kind for the
// phone apps only; the browser never does, at any width. And the new calls (safeArea, windowLayout, openInApp,
// onBack) answer on every platform.
import { describe, expect, it, vi } from 'vitest';
import { applyPlatformLook, platformLook } from '../src/platform/look.ts';
import { detectPlatform, nativeSeams, nullPlatform } from '../src/platform/index.ts';
import { loadPlatform } from '../src/platform/load.ts';
import type { SessionId, Target } from '@wisp/client';
import type { BackEvent, CapacitorGlobal, PlatformWindow, Rect } from '../src/platform/types.ts';

interface Fake extends PlatformWindow {
  opened: string[];
  fire(type: string, detail?: unknown): void;
}

/** A window at `width` px; `coarse` is a touch screen; `standalone` a Home Screen web app. */
function fakeWindow(o: { width?: number; height?: number; coarse?: boolean; standalone?: boolean; ua?: string; cap?: CapacitorGlobal; tauri?: boolean; segments?: Rect[] } = {}): Fake {
  const width = o.width ?? 1440;
  const listeners = new Map<string, Set<(e: Event) => void>>();
  const opened: string[] = [];
  const media = (q: string): MediaQueryList => {
    const max = /max-width:\s*(\d+)px/.exec(q);
    const matches = q.includes('pointer: coarse') ? o.coarse === true : q.includes('display-mode: standalone') ? o.standalone === true : max ? width <= Number(max[1]) : false;
    return { matches, media: q, addEventListener: () => {}, removeEventListener: () => {} } as unknown as MediaQueryList;
  };
  return {
    navigator: { platform: o.ua ?? 'iPhone', userAgent: o.ua ?? 'iPhone' } as Navigator,
    document,
    matchMedia: media,
    addEventListener: (t, fn) => void (listeners.get(t) ?? listeners.set(t, new Set()).get(t))?.add(fn),
    removeEventListener: (t, fn) => void listeners.get(t)?.delete(fn),
    open: (url) => void opened.push(url),
    location: { reload: () => {}, origin: 'https://box.grid.trywisp.dev' },
    innerWidth: width,
    innerHeight: o.height ?? 844,
    ...(o.segments && { viewport: { segments: o.segments } }),
    ...(o.cap && { Capacitor: o.cap }),
    ...(o.tauri && { __TAURI_INTERNALS__: { invoke: () => Promise.resolve(null) } }),
    opened,
    fire(type, detail) {
      for (const fn of listeners.get(type) ?? []) fn(new CustomEvent(type, { detail }));
    },
  };
}

const native = (platform: 'android' | 'ios', plugins: CapacitorGlobal['Plugins'] = {}): CapacitorGlobal => ({ isNativePlatform: () => true, getPlatform: () => platform, Plugins: plugins });

function root(): Element {
  const el = document.createElement('html');
  return el;
}

// The entry loads the platform it runs on (ADR-0105's first screen): a browser's page carries only the browser's, the
// desktop app's, Android's and the iPhone's come with an import of their own; each is the one detectPlatform picks
describe('loadPlatform', () => {
  it('a_browser_loads_only_its_own_platform_and_the_apps_load_theirs', async () => {
    const cases: [PlatformWindow, string][] = [
      [fakeWindow({ width: 1440, ua: 'MacIntel' }), 'browser'],
      [fakeWindow({ width: 900, ua: 'MacIntel', tauri: true }), 'desktop'],
      [fakeWindow({ width: 390, coarse: true, cap: native('android') }), 'android'],
      [fakeWindow({ width: 390, coarse: true, cap: native('ios') }), 'ios'],
      [{ ...fakeWindow({ width: 390 }), wispAndroid: {} }, 'android'],
    ];
    for (const [w, kind] of cases) {
      expect((await loadPlatform(w)).kind).toBe(kind);
      expect(detectPlatform(w).kind).toBe(kind);
    }
  });
});

describe('data-platform', () => {
  it('a_browser_never_sets_data_platform', () => {
    // a phone's browser at 390 px, a Home Screen web app at 320 px, a desktop browser, the desktop app
    const browsers = [
      fakeWindow({ width: 390, coarse: true }),
      fakeWindow({ width: 320, coarse: true, standalone: true }),
      fakeWindow({ width: 1440, ua: 'MacIntel' }),
      fakeWindow({ width: 900, ua: 'MacIntel', tauri: true }),
    ];
    for (const w of browsers) {
      const p = detectPlatform(w);
      expect(['browser', 'desktop']).toContain(p.kind);
      const el = root();
      expect(applyPlatformLook(el, p)).toBeUndefined();
      expect(el.hasAttribute('data-platform')).toBe(false);
    }
    // a stale attribute (a page that was once an app's) is taken off
    const el = root();
    el.setAttribute('data-platform', 'ios');
    applyPlatformLook(el, nullPlatform());
    expect(el.hasAttribute('data-platform')).toBe(false);
  });

  it('the phone apps set their look', () => {
    for (const kind of ['android', 'ios'] as const) {
      const p = detectPlatform(fakeWindow({ width: 390, coarse: true, cap: native(kind) }));
      expect(p.kind).toBe(kind);
      expect(p.phone).toBe(true);
      expect(platformLook(p)).toBe(kind);
      const el = root();
      expect(applyPlatformLook(el, p)).toBe(kind);
      expect(el.getAttribute('data-platform')).toBe(kind);
    }
    // MainActivity's bridge without Capacitor is still the Android app
    const w = fakeWindow({ width: 390 });
    expect(detectPlatform({ ...w, wispAndroid: {} }).kind).toBe('android');
  });

  it('only the phone apps are phones: a browser at phone width is not', () => {
    expect(detectPlatform(fakeWindow({ width: 390, coarse: true })).phone).toBe(false);
    expect(detectPlatform(fakeWindow({ tauri: true })).phone).toBe(false);
    expect(nullPlatform().phone).toBe(false);
  });
});

describe('the new platform calls', () => {
  it('windowLayout gives the M3 size class and a foldable hinge', () => {
    expect(detectPlatform(fakeWindow({ width: 390 })).windowLayout()).toEqual({ width: 390, height: 844, size: 'compact' });
    expect(detectPlatform(fakeWindow({ width: 600 })).windowLayout().size).toBe('medium');
    expect(detectPlatform(fakeWindow({ width: 839 })).windowLayout().size).toBe('medium');
    expect(detectPlatform(fakeWindow({ width: 840 })).windowLayout().size).toBe('expanded');
    // two screens side by side, a 20 px gap between them
    const fold = fakeWindow({ width: 860, height: 700, cap: native('android'), segments: [{ x: 0, y: 0, width: 420, height: 700 }, { x: 440, y: 0, width: 420, height: 700 }] });
    expect(detectPlatform(fold).windowLayout().hinge).toEqual({ x: 420, y: 0, width: 20, height: 700 });
    // stacked (a fold held flat, hinge across)
    const book = fakeWindow({ width: 700, height: 860, segments: [{ x: 0, y: 0, width: 700, height: 420 }, { x: 0, y: 440, width: 700, height: 420 }] });
    expect(detectPlatform(book).windowLayout().hinge).toEqual({ x: 0, y: 420, width: 700, height: 20 });
  });

  it('safeArea answers numbers everywhere (zero with no insets)', () => {
    for (const w of [fakeWindow(), fakeWindow({ cap: native('ios') }), fakeWindow({ tauri: true })]) {
      expect(detectPlatform(w).safeArea()).toEqual({ top: 0, right: 0, bottom: 0, left: 0 });
    }
    expect(nullPlatform().safeArea()).toEqual({ top: 0, right: 0, bottom: 0, left: 0 });
  });

  it('openInApp uses the in-app browser in the apps, a tab in the browser', async () => {
    const browser = fakeWindow();
    detectPlatform(browser).openInApp('https://example.com/a');
    expect(browser.opened).toEqual(['https://example.com/a']);
    const shown: unknown[] = [];
    const app = fakeWindow({ cap: native('ios', { Browser: { open: async (a) => void shown.push(a) } }) });
    detectPlatform(app).openInApp('https://example.com/b');
    expect(shown).toEqual([{ url: 'https://example.com/b' }]);
    expect(app.opened).toEqual([]);
    // an app build without the Browser plugin still opens it (outside)
    const old = fakeWindow({ cap: native('android') });
    detectPlatform(old).openInApp('https://example.com/c');
    await Promise.resolve();
    await Promise.resolve();
    expect(old.opened).toEqual(['https://example.com/c']);
  });

  // IOS-07: the iPhone app's sign-in left for the Safari app; its own plugin's openInApp (SFSafariViewController over
  // the app, closed by the page once allowed) comes first, as Android's Custom Tab does
  it('the_iphone_app_opens_sign_in_over_the_app_through_its_own_plugin', () => {
    const own: unknown[] = [];
    const browser: unknown[] = [];
    const app = fakeWindow({ cap: native('ios', { WispSsh: { openInApp: async (a) => void own.push(a) }, Browser: { open: async (a) => void browser.push(a) } }) });
    detectPlatform(app).openInApp('https://grid.trywisp.dev/auth/apple/start');
    expect(own).toEqual([{ url: 'https://grid.trywisp.dev/auth/apple/start' }]);
    expect(browser).toEqual([]);
    expect(app.opened).toEqual([]);
  });

  // the owner (2026-11-19): links from the desktop app didn't reach the browser. The shell sends a window.open out
  // (desktop/src-tauri main.rs on_new_window); the page's opener IPC is refused (capability.json), and a window.open
  // made only after that refusal comes after the click, where a webview may hold it as an unasked popup.
  it('the desktop app opens a link out in the click itself, never over the opener IPC', () => {
    const w = fakeWindow({ ua: 'MacIntel' });
    const asked: string[] = [];
    const tauri = { invoke: (cmd: string) => (asked.push(cmd), Promise.reject(new Error(`${cmd} not allowed`))) };
    const p = detectPlatform({ ...w, __TAURI_INTERNALS__: tauri });
    expect(p.kind).toBe('desktop');
    p.openExternal('https://github.com/WispAgents/wisp/pull/1');
    p.openInApp('https://example.com/preview');
    expect(w.opened).toEqual(['https://github.com/WispAgents/wisp/pull/1', 'https://example.com/preview']);
    expect(asked.filter((c) => c.startsWith('plugin:opener'))).toEqual([]);
  });

  // the desktop app's WKWebView may collect a detached file input while its panel is up (a busy task page), and then
  // `change` never came: no chip under the follow-up, and Attach stayed greyed out
  it('the_file_picker_keeps_its_input_in_the_page_until_a_pick_and_then_takes_it_out', async () => {
    const w = fakeWindow({ ua: 'MacIntel' });
    const p = detectPlatform({ ...w, __TAURI_INTERNALS__: { invoke: () => Promise.resolve(null) } });
    let shown: HTMLInputElement | undefined;
    const click = HTMLInputElement.prototype.click;
    HTMLInputElement.prototype.click = function (this: HTMLInputElement) {
      shown = this;
    };
    try {
      const picked = p.pickFiles({ multiple: true });
      const input = shown as HTMLInputElement;
      expect(input.isConnected).toBe(true);
      expect(input.hidden).toBe(true);
      const file = new File(['hi'], 'a.txt', { type: 'text/plain' });
      Object.defineProperty(input, 'files', { value: [file] });
      input.dispatchEvent(new Event('change'));
      expect(await picked).toEqual([file]);
      expect(input.isConnected).toBe(false);
    } finally {
      HTMLInputElement.prototype.click = click;
    }
  });

  it('the_file_picker_closed_without_a_pick_answers_none_even_with_no_cancel_event', async () => {
    vi.useFakeTimers();
    const w = fakeWindow({ ua: 'MacIntel' });
    const p = detectPlatform({ ...w, __TAURI_INTERNALS__: { invoke: () => Promise.resolve(null) } });
    let shown: HTMLInputElement | undefined;
    const click = HTMLInputElement.prototype.click;
    HTMLInputElement.prototype.click = function (this: HTMLInputElement) {
      shown = this;
    };
    try {
      const picked = p.pickFiles();
      // the panel closed: the window has its focus back, and no change or cancel comes
      w.fire('focus');
      vi.advanceTimersByTime(1000);
      expect(await picked).toEqual([]);
      expect(shown?.isConnected).toBe(false);
    } finally {
      HTMLInputElement.prototype.click = click;
      vi.useRealTimers();
    }
  });

  it('onBack passes the native gesture through in the apps and never fires in a browser', () => {
    const w = fakeWindow({ cap: native('android') });
    const seen: BackEvent[] = [];
    const stop = detectPlatform(w).onBack((e) => seen.push(e));
    w.fire('wisp-back', { phase: 'start', edge: 'left' });
    w.fire('wisp-back', { phase: 'progress', edge: 'left', progress: 0.4 });
    w.fire('wisp-back', { phase: 'progress', edge: 'left', progress: 7 }); // clamped
    w.fire('wisp-back', { phase: 'nonsense' }); // ignored
    w.fire('wisp-back', { phase: 'commit' });
    stop();
    w.fire('wisp-back', { phase: 'cancel' });
    expect(seen).toEqual([{ phase: 'start', edge: 'left' }, { phase: 'progress', edge: 'left', progress: 0.4 }, { phase: 'progress', edge: 'left', progress: 1 }, { phase: 'commit' }]);

    const b = fakeWindow();
    const none: BackEvent[] = [];
    detectPlatform(b).onBack((e) => none.push(e));
    b.fire('wisp-back', { phase: 'commit' });
    expect(none).toEqual([]);
  });
});

describe('the phone apps’ native seams (ADR-0065 step 8)', () => {
  const cap = (methods: Record<string, (args?: unknown) => Promise<unknown>>): CapacitorGlobal => ({ isNativePlatform: () => true, Plugins: { WispSsh: methods } });

  it('the_native_seams_answer_unsupported_until_the_native_side_has_them', async () => {
    const refuse = async (): Promise<never> => {
      throw new Error('not implemented');
    };
    const p = nativeSeams(cap({ secureGet: refuse, secureSet: refuse, secureRemove: refuse, scanCode: refuse, registerPush: refuse }), 'android');
    expect(await p.secureStore.get('k')).toBeNull();
    expect(await p.secureStore.set('k', 'v')).toBe('unsupported');
    await expect(p.secureStore.remove('k')).resolves.toBeUndefined();
    expect(await p.scanCode?.()).toBe('unsupported');
    expect(await p.registerPush()).toBe('unsupported');
    expect(nativeSeams(undefined, 'ios').scanCode, 'nor a WebView without the native side: no scanner at all').toBeUndefined();
    const web = detectPlatform(fakeWindow());
    expect(web.secureStore ?? web.scanCode ?? web.registerPush, 'a browser has none').toBeUndefined();
  });

  it('the_native_seams_pass_what_the_native_side_answers', async () => {
    const vault = new Map<string, string>();
    const key = (a: unknown): string => (a as { key: string }).key;
    const p = nativeSeams(
      cap({
        secureGet: async (a) => ({ value: vault.get(key(a)) ?? null }),
        secureSet: async (a) => {
          vault.set(key(a), (a as { value: string }).value);
          return {};
        },
        secureRemove: async (a) => {
          vault.delete(key(a));
          return {};
        },
        scanCode: async () => ({ text: 'wisp+ssh://me@studio?fp=x' }),
        registerPush: async () => ({ handle: 'h1', publicKey: 'pk' }),
      }),
      'ios',
    );
    expect(await p.secureStore.set('wisp.k', 'sealed')).toBe('set');
    expect(await p.secureStore.get('wisp.k')).toBe('sealed');
    await p.secureStore.remove('wisp.k');
    expect(await p.secureStore.get('wisp.k')).toBeNull();
    expect(await p.scanCode?.()).toEqual({ text: 'wisp+ssh://me@studio?fp=x' });
    expect(await p.registerPush()).toEqual({ handle: 'h1', publicKey: 'pk', platform: 'ios' });
  });

  // the Android app had no scanCode, yet the seam was always there: Add computer's main button always ended in "type it
  // by hand". It's there only when the plugin has the method, and it reads each answer the scanner gives
  it('the_scanner_is_there_only_when_the_native_side_has_it_and_reads_its_answers', async () => {
    expect(nativeSeams(cap({ secureGet: async () => ({}) }), 'android').scanCode, 'an app without it').toBeUndefined();
    const answer = (r: unknown) => nativeSeams(cap({ scanCode: async () => r }), 'android').scanCode?.();
    expect(await answer({ denied: true })).toBe('denied');
    expect(await answer({})).toBe('cancelled');
    expect(await answer({ cancelled: true })).toBe('cancelled');
    expect(await answer({ text: '' })).toBe('cancelled');
    expect(await answer({ text: 'wisp+ssh://me@studio?fp=x' })).toEqual({ text: 'wisp+ssh://me@studio?fp=x' });
    const rejected = nativeSeams(cap({ scanCode: () => Promise.reject(new Error('no')) }), 'android');
    expect(await rejected.scanCode?.()).toBe('unsupported');
  });
});

// Android's Share had no way out (no Share plugin in the build, no navigator.share in the System WebView): every Share
// was a silent copy. The app's own chooser (WispSsh.share) comes first; an app without it falls back as before
describe('links out of the iPhone app', () => {
  it('the_iphone_app_opens_a_link_in_safari_through_its_plugin_and_a_tab_without_it', async () => {
    const asked: unknown[] = [];
    const w = fakeWindow({ cap: native('ios', { WispSsh: { openExternal: async (a) => void asked.push(a) } }) });
    detectPlatform(w).openExternal('https://grid.trywisp.dev/auth/github/start');
    expect(asked).toEqual([{ url: 'https://grid.trywisp.dev/auth/github/start' }]);
    expect(w.opened).toEqual([]);
    // a refusal (or an app without the plugin) still opens it
    const refused = fakeWindow({ cap: native('ios', { WispSsh: { openExternal: () => Promise.reject(new Error('Not a web address.')) } }) });
    detectPlatform(refused).openExternal('https://example.com/a');
    await Promise.resolve();
    await Promise.resolve();
    expect(refused.opened).toEqual(['https://example.com/a']);
    const old = fakeWindow({ cap: native('ios') });
    detectPlatform(old).openExternal('https://example.com/b');
    expect(old.opened).toEqual(['https://example.com/b']);
  });
});

describe('share in the Android app', () => {
  it('the_app_s_own_share_sheet_takes_a_share', async () => {
    const asked: unknown[] = [];
    const w = fakeWindow({ cap: native('android', { WispSsh: { share: async (a) => (asked.push(a), { shared: true }) } }) });
    expect(await detectPlatform(w).share({ title: 'PR', text: 'Look', url: 'https://github.com/x/1' })).toBe('shared');
    expect(asked).toEqual([{ title: 'PR', text: 'Look', url: 'https://github.com/x/1' }]);
    const told = fakeWindow({ cap: native('android', { WispSsh: { share: async () => ({ cancelled: true }) } }) });
    expect(await detectPlatform(told).share({ text: 'x' })).toBe('cancelled');
    // without it (or an older app refusing it): the browser's answer, as before
    const old = fakeWindow({ cap: native('android', { WispSsh: { share: () => Promise.reject(new Error('not implemented')) } }) });
    expect(await detectPlatform(old).share({ text: 'x' })).toBe('unsupported');
    expect(await detectPlatform(fakeWindow({ cap: native('android') })).share({ text: 'x' })).toBe('unsupported');
  });
});

// A phone's browser and the installed web app: Chrome on Android has no `new Notification` (it throws 'Illegal
// constructor'), so no task's note ever showed there, and notify rejected. A page the worker controls shows it through
// the worker's registration, with the task's link for the tap (sw.ts notificationclick); the worker's `{t:'open'}`
// back is the onOpen listeners'.
describe('notifications in the browser', () => {
  type Shown = { title: string; o: NotificationOptions & { data?: unknown } };
  function swWindow(o: { controller: boolean; constructs?: () => void }) {
    const shown: Shown[] = [];
    const closed: string[] = [];
    const msg = new Set<(e: MessageEvent<unknown>) => void>();
    const built: string[] = [];
    class FakeNote {
      static permission = 'granted';
      static requestPermission = async () => 'granted';
      onclick: (() => void) | null = null;
      constructor(title: string) {
        o.constructs?.();
        built.push(title);
      }
      close(): void {}
    }
    const registration = {
      showNotification: async (title: string, opts: Shown['o']) => void shown.push({ title, o: opts }),
      getNotifications: async (q?: { tag?: string }) => [{ close: () => void closed.push(q?.tag ?? '') }],
    };
    const serviceWorker = { controller: o.controller ? {} : null, ready: Promise.resolve(registration), addEventListener: (_t: string, fn: (e: MessageEvent<unknown>) => void) => void msg.add(fn) };
    const base = fakeWindow({ width: 390, coarse: true });
    const w: PlatformWindow = { ...base, navigator: { ...base.navigator, serviceWorker } as unknown as Navigator, Notification: FakeNote as unknown as typeof Notification };
    return { w, shown, built, closed, post: (data: unknown) => msg.forEach((fn) => fn({ data } as MessageEvent<unknown>)) };
  }

  it('a_page_the_worker_controls_shows_the_note_through_its_registration_with_the_tasks_link', async () => {
    const f = swWindow({ controller: true });
    const p = detectPlatform(f.w);
    expect(await p.notify({ title: 'Fix login', body: 'Done', tag: 'p:s1', target: { to: 'main', main: { kind: 'task', id: 'p:s1' as SessionId } } })).toBe('shown');
    expect(f.shown).toEqual([{ title: 'Fix login', o: { body: 'Done', tag: 'p:s1', data: { url: '/task/p%3As1' } } }]);
    expect(f.built, 'never the constructor').toEqual([]);
    // opening the task takes it away again
    await p.clearNote?.('p:s1');
    expect(f.closed).toEqual(['p:s1']);
  });

  it('a_constructor_that_throws_answers_unsupported_and_never_rejects', async () => {
    const f = swWindow({
      controller: false,
      constructs: () => {
        throw new TypeError("Failed to construct 'Notification': Illegal constructor.");
      },
    });
    await expect(detectPlatform(f.w).notify({ title: 'x', tag: 't' })).resolves.toBe('unsupported');
  });

  it('the_workers_open_message_reaches_the_onOpen_listeners_as_a_target', () => {
    const f = swWindow({ controller: true });
    const seen: Target[] = [];
    detectPlatform(f.w).onOpen((t) => seen.push(t));
    f.post({ t: 'open', url: '/task/p%3As1' });
    f.post({ t: 'update' });
    f.post({ t: 'open', url: '/task/p%3As2?side=changes%3Ap%3As2' });
    expect(seen).toEqual([
      { to: 'main', main: { kind: 'task', id: 'p:s1' } },
      { to: 'side', main: { kind: 'task', id: 'p:s2' }, side: { kind: 'changes', id: 'p:s2' } },
    ]);
  });
});

// The Android app posted every note under a random id, so a task's later note sat beside its earlier one, and none
// went when you opened the task: the tag is the id now, and the app's plugin takes a note away by it. The iPhone app
// had no plugin at all; its own (NotificationsPlugin.swift) takes the same tags.
describe('notifications in the phone apps', () => {
  it.each(['android', 'ios'] as const)('a_notes_tag_is_its_id_and_a_note_without_one_gets_a_string_id (%s)', async (kind) => {
    const scheduled: { id: unknown }[] = [];
    const removed: unknown[] = [];
    const w = fakeWindow({
      cap: native(kind, {
        LocalNotifications: {
          schedule: async (a) => void scheduled.push(...(a as { notifications: { id: unknown }[] }).notifications),
          removeDelivered: async (a) => void removed.push(a),
        },
      }),
    });
    const p = detectPlatform(w);
    expect(await p.notify({ title: 'a', tag: 'task-1' })).toBe('shown');
    expect(await p.notify({ title: 'b', tag: 'task-1' })).toBe('shown');
    expect(await p.notify({ title: 'c' })).toBe('shown');
    expect(scheduled.map((n) => n.id).slice(0, 2)).toEqual(['task-1', 'task-1']);
    expect(typeof scheduled[2]?.id).toBe('string');
    await p.clearNote?.('task-1');
    expect(removed).toEqual([{ notifications: [{ id: 'task-1' }] }]);
  });
});

describe('notification permission in the phone apps', () => {
  it('the_phone_apps_permission_is_its_local_notifications_plugins_not_the_webviews', async () => {
    let display = 'prompt';
    const w = fakeWindow({
      cap: native('android', {
        LocalNotifications: {
          checkPermissions: async () => ({ display }),
          requestPermissions: async () => {
            display = 'granted';
            return { display };
          },
        },
      }),
    });
    const p = detectPlatform(w);
    // the WebView has no Notification API: the browser's answer was 'unsupported', so Settings' switch stayed disabled
    expect(await p.notifyPermission()).toBe('prompt');
    expect(await p.requestNotify()).toBe('granted');
    expect(await p.notifyPermission()).toBe('granted');
  });

  it('prompt_with_rationale_still_asks_and_a_build_without_the_plugin_is_unsupported', async () => {
    const ios = detectPlatform(fakeWindow({ cap: native('ios', { LocalNotifications: { checkPermissions: async () => ({ display: 'prompt-with-rationale' }) } }) }));
    expect(await ios.notifyPermission()).toBe('prompt');
    const bare = detectPlatform(fakeWindow({ cap: native('android', {}) }));
    expect(await bare.notifyPermission()).toBe('unsupported');
  });
});
