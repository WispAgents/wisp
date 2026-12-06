// R2-12: an SSH password dialog's field brought the keyboard up, the page shrank over it and the bottom navigation bar
// rode on the keyboard under the scrim. While an Android dialog is up the body carries data-dialog, and android.css
// hides the bar (its space kept, so nothing jumps when the dialog goes).
/// <reference types="vite/client" />
import CSS from '../src/css/platform/android.css?raw';
import { createSignal } from 'solid-js';
import { expect, test } from 'vitest';
import { frame, mount, part, tick, until } from './helpers.tsx';
import '../src/controls/phone.tsx'; // the phone chunk the surface loads
import { Dialog } from '../src/controls/Dialog.tsx';
import { preloadControls } from '../src/controls/lazy-part.ts';
import { PlatformLookProvider } from '../src/platform/PlatformLook.tsx';

test('an_android_dialog_marks_the_body_while_it_is_up_and_the_bar_hides_under_it', async () => {
  await preloadControls();
  mount(() => (
    <PlatformLookProvider look={() => 'android'}>
      <Dialog title="Sign in" trigger={{ label: 'Sign in…' }} part="t.pw">
        <input />
      </Dialog>
    </PlatformLookProvider>
  ));
  expect(document.body.hasAttribute('data-dialog')).toBe(false);
  part('t.pw.trigger')?.click();
  await tick(20);
  await frame();
  expect(part('t.pw')).not.toBeNull();
  await until(() => document.body.hasAttribute('data-dialog'));
  expect(document.body.hasAttribute('data-dialog')).toBe(true);
  (document.querySelector("[data-part='t.pw'] [data-kit='dialog-head'] [data-kit='icon-button']") as HTMLElement | null)?.click();
  await tick(20);
  expect(document.body.hasAttribute('data-dialog')).toBe(false);
  expect(CSS).toContain("body[data-dialog] [data-kit='nav-bar'] { visibility: hidden; }");
});

test('a_small_android_dialog_an_alert_marks_the_body_too', async () => {
  // the SSH password dialog is size sm: a phone alert, which took an earlier branch and never set the mark
  await preloadControls();
  const [open, setOpen] = createSignal(true);
  mount(() => (
    <PlatformLookProvider look={() => 'android'}>
      <Dialog title="Sign in to studio" size="sm" open={open()} onOpenChange={setOpen} part="t.alert">
        <input />
      </Dialog>
    </PlatformLookProvider>
  ));
  await tick(20);
  await frame();
  await until(() => document.body.hasAttribute('data-dialog'));
  expect(part('t.alert')?.hasAttribute('data-alert')).toBe(true);
  expect(document.body.hasAttribute('data-dialog')).toBe(true);
  setOpen(false);
  await until(() => !document.body.hasAttribute('data-dialog'));
  expect(document.body.hasAttribute('data-dialog')).toBe(false);
});
