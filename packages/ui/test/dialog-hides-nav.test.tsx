// R2-12: an SSH password dialog's field brought the keyboard up, the page shrank over it and the bottom navigation bar
// rode on the keyboard under the scrim. While an Android dialog is up the body carries data-dialog, and android.css
// hides the bar (its space kept, so nothing jumps when the dialog goes).
/// <reference types="vite/client" />
import CSS from '../src/css/platform/android.css?raw';
import SCRIM_CSS from '../src/css/platform/android-scrim.css?raw';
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
  expect(document.body.hasAttribute('data-scrim'), 'R2-19: the bars dim with the scrim').toBe(true);
  // R5-01: the canvas too, so the strip a closing keyboard leaves isn't page-white under a grey scrim
  expect(document.documentElement.hasAttribute('data-scrim')).toBe(true);
  expect(SCRIM_CSS).toContain(":root[data-platform='android'][data-scrim] { background-color: color-mix(in srgb, var(--bg), rgb(0 0 0) 32%); }");
  (document.querySelector("[data-part='t.pw'] [data-kit='dialog-head'] [data-kit='icon-button']") as HTMLElement | null)?.click();
  await tick(20);
  expect(document.body.hasAttribute('data-dialog')).toBe(false);
  expect(document.documentElement.hasAttribute('data-scrim'), 'the canvas is the page again').toBe(false);
  // only with the keyboard up (the app's keyboard.ts marks it): without it the bar stays where it is, under the scrim
  expect(CSS).toContain("body[data-dialog][data-keyboard] [data-kit='nav-bar'] { visibility: hidden; }");
  expect(CSS).not.toContain("body[data-dialog] [data-kit='nav-bar']");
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

test('a_full_screen_android_sheet_dims_no_bars', async () => {
  // R2-19's mark is for a scrim the page shows through; Settings (size full) covers the page: the bars keep its colour
  await preloadControls();
  const [open, setOpen] = createSignal(true);
  mount(() => (
    <PlatformLookProvider look={() => 'android'}>
      <Dialog title="Settings" size="full" open={open()} onOpenChange={setOpen} part="t.full">
        body
      </Dialog>
    </PlatformLookProvider>
  ));
  await tick(20);
  await frame();
  expect(part('t.full')).not.toBeNull();
  expect(document.body.hasAttribute('data-scrim')).toBe(false);
  setOpen(false);
});
