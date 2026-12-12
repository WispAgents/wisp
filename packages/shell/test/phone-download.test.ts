// Download in the Android app (v1 #507, Saves.java): its WebView ignores `<a download>` and opened the picture in place
// of wisp, so the platform hands the address to wispAndroid.save and settles on the `wisp-saved` event with its id.
import { expect, test } from 'vitest';
import { androidPlatform, androidSave } from '../src/platform/android.ts';
import type { PlatformWindow } from '../src/platform/types.ts';

function fakeWindow(app: PlatformWindow['wispAndroid']): PlatformWindow & { fire(type: string, detail: unknown): void } {
  const fns = new Map<string, ((e: Event) => void)[]>();
  const mq = { matches: false } as MediaQueryList;
  return {
    navigator: { platform: 'Linux', userAgent: 'wispMobile' } as Navigator,
    document: {} as Document,
    matchMedia: () => mq,
    addEventListener: (t: string, fn: (e: Event) => void) => void fns.set(t, [...(fns.get(t) ?? []), fn]),
    removeEventListener: () => {},
    open: () => null,
    location: { reload: () => {}, origin: 'http://127.0.0.1:4791' },
    ...(app && { wispAndroid: app }),
    fire(type, detail) {
      for (const f of fns.get(type) ?? []) f({ type, detail } as unknown as Event);
    },
  };
}

test('the Android app saves a Download natively and answers where it went or why not_v1_android_download', async () => {
  const asked: [string, string, string][] = [];
  const w = fakeWindow({ save: (id, url, name) => void asked.push([id, url, name]) });
  const save = androidPlatform(w).saveFile;
  expect(save).toBeDefined();
  const one = save?.('http://127.0.0.1:4791/api/file?path=a.png', 'a.png');
  const two = save?.('http://127.0.0.1:4791/api/file?path=b.mp4', 'b.mp4');
  expect(asked.map((a) => a.slice(1))).toEqual([
    ['http://127.0.0.1:4791/api/file?path=a.png', 'a.png'],
    ['http://127.0.0.1:4791/api/file?path=b.mp4', 'b.mp4'],
  ]);
  const [a, b] = asked;
  // answers come back in any order, each to its own Download; an unknown id is ignored
  w.fire('wisp-saved', { id: 'nope', where: 'x' });
  w.fire('wisp-saved', { id: b?.[0], where: null, error: 'the computer answered 404' });
  w.fire('wisp-saved', { id: a?.[0], where: 'Pictures/wisp', error: null });
  await expect(one).resolves.toBe('Pictures/wisp');
  await expect(two).rejects.toThrow('the computer answered 404');
  // Android 8 and 9: the share sheet took it, so there's no folder to name
  const three = save?.('data:text/plain,hi', 'hi.txt');
  w.fire('wisp-saved', { id: asked[2]?.[0], where: '', error: null });
  await expect(three).resolves.toBe('');
});

test('an older app without the save handler has no native Download: the page keeps its own_v1_android_download', () => {
  expect(androidSave(fakeWindow({}))).toBeUndefined();
  expect(androidSave(fakeWindow(undefined))).toBeUndefined();
  expect(androidPlatform(fakeWindow({})).saveFile).toBeUndefined();
});

test('the saved toast’s Open shows the folder in the Files app, where an APK installs from_android_open_saved', () => {
  const asked: string[] = [];
  const p = androidPlatform(fakeWindow({ save: () => {}, openSaved: (where) => (asked.push(where), where === 'Download/wisp') }));
  expect(p.openSaved?.('Download/wisp')).toBe(true);
  // the app said no (a folder it didn't write, no Files app): the shell says so in a toast
  expect(p.openSaved?.('Documents')).toBe(false);
  expect(asked).toEqual(['Download/wisp', 'Documents']);
  // an older app: no Open on the toast
  expect(androidPlatform(fakeWindow({ save: () => {} })).openSaved).toBeUndefined();
});
