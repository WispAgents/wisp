// The Capacitor Android app (mobile/android). Its Java stays as it is (plan §7): WispSsh opens links
// outside, and the stock Capacitor plugins (Share, Haptics, LocalNotifications) are used when the
// build has them. Anything not wired yet falls back to the WebView's own browser APIs, which on
// Android cover share, vibrate and the file picker.

import { browserPlatform } from './browser.ts';
import { capacitorPlatform, pluginFn } from './capacitor.ts';
import type { Dictation, DictationEvent, Platform, PlatformWindow } from './types.ts';

/** The app's speech recognizer (Dictation.java): `wisp-dictation` events on the window, one listener at a time.
 * An app without it (older) or a phone without a speech service: none, so no mic shows. */
export function androidDictation(w: PlatformWindow): Dictation | undefined {
  const app = w.wispAndroid;
  const { dictate, dictateStop } = app ?? {};
  if (!app || typeof dictate !== 'function' || typeof dictateStop !== 'function' || app.dictation?.() !== true) return undefined;
  let cur: ((e: DictationEvent) => void) | undefined;
  w.addEventListener('wisp-dictation', (e) => {
    const d = (e as CustomEvent<{ state?: string; text?: string; error?: string } | null>).detail ?? {};
    const fn = cur;
    if (!fn || !d.state) return;
    if (d.state === 'partial' || d.state === 'final') fn({ state: d.state, text: d.text ?? '' });
    // SpeechRecognizer's loudness, 0..1 (Dictation.java scales it): the composer's wave (ADR-0209)
    else if (d.state === 'level') fn({ state: 'level', level: Number(d.text) });
    else if (d.state === 'error') fn({ state: 'error', error: (d.error || 'failed') as never, ...(d.text ? { text: d.text } : {}) });
    else if (d.state === 'listening' || d.state === 'end') fn({ state: d.state });
    if (d.state === 'end' || d.state === 'error') cur = undefined;
  });
  return {
    native: true,
    start(onEvent) {
      if (cur) {
        cur({ state: 'end' }); // the box that was listening lets go
        dictateStop.call(app);
      }
      cur = onEvent;
      dictate.call(app);
      return () => {
        if (cur === onEvent) dictateStop.call(app); // the final result still comes, then `end`
      };
    },
  };
}

/** Download in the app (Saves.java, v1 #507): its WebView ignores `<a download>` and would open the file in place of
 * wisp, so the address goes to `wispAndroid.save`, which fetches it with the WebView's cookies into Pictures, Movies
 * or Download/wisp and answers with a `wisp-saved` event carrying the id it was given. An older app: none. */
export function androidSave(w: PlatformWindow): ((url: string, name: string) => Promise<string>) | undefined {
  const app = w.wispAndroid;
  const save = app?.save;
  if (!app || typeof save !== 'function') return undefined;
  const waiting = new Map<string, { ok: (where: string) => void; no: (e: Error) => void }>();
  let n = 0;
  w.addEventListener('wisp-saved', (e) => {
    const d = (e as CustomEvent<{ id?: string; where?: string | null; error?: string | null } | null>).detail ?? {};
    const p = d.id === undefined ? undefined : waiting.get(d.id);
    if (!p || d.id === undefined) return;
    waiting.delete(d.id);
    if (d.error) p.no(new Error(d.error));
    else p.ok(d.where ?? '');
  });
  return (url, name) =>
    new Promise((ok, no) => {
      const id = `s${++n}`;
      waiting.set(id, { ok, no });
      save.call(app, id, url, name);
    });
}

export function androidPlatform(w: PlatformWindow): Platform {
  const base = browserPlatform(w);
  const open = pluginFn(w.Capacitor, 'WispSsh', 'openExternal');
  const openExternal = (url: string): void => {
    if (open) void open({ url }).catch(() => base.openExternal(url));
    else base.openExternal(url);
  };
  // a sign-in page over the app: the app's own Custom Tab (WispSshPlugin.openInApp; R1-14: it was a full Chrome tab
  // that stayed open after), else @capacitor/browser's, else the browser
  const inApp = pluginFn(w.Capacitor, 'WispSsh', 'openInApp');
  const dictation = androidDictation(w);
  const saveFile = androidSave(w);
  const app = w.wispAndroid;
  const openSaved = app?.openSaved;
  const cap = capacitorPlatform(w, 'android', openExternal);
  return {
    ...cap,
    openInApp: (url) => (inApp ? void inApp({ url }).catch(() => cap.openInApp(url)) : cap.openInApp(url)),
    // an older app has no camera handler: its attach button stays the file picker
    camera: w.wispAndroid?.camera?.() === true,
    // the WebView's own Web Speech API answers nothing on Android: the app's recognizer or none
    dictation,
    ...(saveFile && { saveFile }),
    // the saved toast's Open (an older app: none)
    ...(typeof openSaved === 'function' && { openSaved: (where: string) => openSaved.call(app, where) === true }),
  };
}
