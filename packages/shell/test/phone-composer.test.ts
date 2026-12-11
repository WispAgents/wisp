// The phone app's composer (F-comp-13): the paperclip offers Take photo, Record video and Choose files where the app has
// its camera handler (v1 attachments.js); browsers and the desktop app see the file picker. The mic (F-comp-14) is
// voice.test.ts.
import { expect, test } from 'vitest';
import { attachAct, PICK } from '../src/frame/capture.ts';
import { androidPlatform } from '../src/platform/android.ts';
import { nullPlatform } from '../src/platform/index.ts';
import type { ShellContext } from '../src/contract.ts';
import type { Platform, PlatformWindow } from '../src/platform/types.ts';

const shellOn = (platform: Platform): ShellContext => ({ platform, t: (k: string) => k }) as unknown as ShellContext;

function fakeWindow(app: PlatformWindow['wispAndroid']): PlatformWindow & { fire(detail: unknown): void; calls: string[] } {
  const fns: ((e: Event) => void)[] = [];
  const mq = { matches: false } as MediaQueryList;
  return {
    navigator: { platform: 'Linux', userAgent: 'wispMobile' } as Navigator,
    document: {} as Document,
    matchMedia: () => mq,
    addEventListener: (_t: string, fn: (e: Event) => void) => fns.push(fn),
    removeEventListener: () => {},
    open: () => null,
    location: { reload: () => {}, origin: 'http://127.0.0.1:4791' },
    ...(app && { wispAndroid: app }),
    calls: [],
    fire(detail) {
      for (const f of fns) f({ type: 'wisp-dictation', detail } as unknown as Event);
    },
  };
}

test('the phone app attach menu offers the camera first then files and a browser opens the picker_v1_attach_menu', () => {
  const picked: unknown[] = [];
  const phone = attachAct(shellOn(nullPlatform({ camera: true })), (o) => picked.push(o), false);
  expect(phone.menu?.items.map((i) => ('value' in i ? i.value : ''))).toEqual(['photo', 'video', 'files']);
  phone.menu?.onSelect('photo');
  phone.menu?.onSelect('video');
  expect(picked).toEqual([PICK.photo, PICK.video]);
  expect(PICK.photo).toEqual({ accept: 'image/*', capture: true });
  const browser = attachAct(shellOn(nullPlatform()), (o) => picked.push(o), false);
  expect(browser.menu).toBeUndefined();
  browser.onClick?.();
  expect(picked.at(-1)).toEqual({ multiple: true });
  // an older app (no camera handler) keeps the file picker
  expect(androidPlatform(fakeWindow({})).camera).toBe(false);
  expect(androidPlatform(fakeWindow({ camera: () => true })).camera).toBe(true);
});
