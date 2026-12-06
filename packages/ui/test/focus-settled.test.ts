// R4-02: Add member on a phone focused Name before its sheet had slid in: the keyboard came up over the bare page, the
// window shrank under a sheet still sliding, and it showed its lower half, then snapped to its top. The focus waits for
// the sheet's own opening animation to end on a phone (it starts a moment after the field mounts); the browser's dialog
// focuses at once.
import { afterEach, expect, test, vi } from 'vitest';
import { focusWhenSettled, SETTLE_MAX_MS, sheetFirstFocus } from '../src/core/focus-settled.ts';

afterEach(() => {
  document.documentElement.removeAttribute('data-platform');
  document.body.replaceChildren();
  vi.useRealTimers();
});

function inSheet(): { sheet: HTMLElement; input: HTMLInputElement } {
  const sheet = document.createElement('div');
  sheet.setAttribute('data-kit', 'sheet');
  const input = document.createElement('input');
  sheet.append(input);
  document.body.append(sheet);
  return { sheet, input };
}

test('on_a_phone_the_field_is_focused_once_its_sheets_own_opening_has_ended', () => {
  document.documentElement.setAttribute('data-platform', 'android');
  const { sheet, input } = inSheet();
  focusWhenSettled(input);
  expect(document.activeElement, 'not yet: no keyboard over a sheet still coming').not.toBe(input);
  // a child's animation ending (the avatar's breathing) is not the sheet's
  input.dispatchEvent(new Event('animationend', { bubbles: true }));
  expect(document.activeElement).not.toBe(input);
  sheet.dispatchEvent(new Event('animationend'));
  expect(document.activeElement).toBe(input);
});

test('a_sheet_that_never_animates_still_gets_its_focus_in_the_end', () => {
  vi.useFakeTimers();
  document.documentElement.setAttribute('data-platform', 'ios');
  const { input } = inSheet();
  focusWhenSettled(input);
  vi.advanceTimersByTime(SETTLE_MAX_MS);
  expect(document.activeElement).toBe(input);
});

test('the_browser_focuses_at_once_and_a_sheet_closed_meanwhile_focuses_nothing', () => {
  const browser = inSheet();
  focusWhenSettled(browser.input);
  expect(document.activeElement, 'the browser waits for nothing').toBe(browser.input);
  browser.input.blur();
  document.body.replaceChildren();
  document.documentElement.setAttribute('data-platform', 'android');
  const { sheet, input } = inSheet();
  focusWhenSettled(input);
  sheet.remove();
  sheet.dispatchEvent(new Event('animationcancel'));
  expect(document.activeElement).not.toBe(input);
});

// R4-02, the cause: the shell's overlay asks for the sheet's first text field as its first focus (Overlays.tsx), so
// Zag's trap focused Name as the sheet mounted. A phone sheet takes the focus itself and gives it to the field once
// it has slid in; a dialog, a button, and the browser are as before.
test('a_phone_sheets_first_field_waits_for_the_sheet_and_the_sheet_holds_the_focus_meanwhile', () => {
  document.documentElement.setAttribute('data-platform', 'android');
  const { sheet, input } = inSheet();
  expect(sheetFirstFocus(input, sheet)).toBe(sheet);
  expect(document.activeElement).not.toBe(input);
  sheet.dispatchEvent(new Event('animationend'));
  expect(document.activeElement).toBe(input);
  const button = document.createElement('button');
  sheet.append(button);
  expect(sheetFirstFocus(button, sheet), 'no keyboard: as asked').toBe(button);
  const dialog = document.createElement('div');
  dialog.setAttribute('data-kit', 'dialog');
  const field = document.createElement('input');
  dialog.append(field);
  document.body.append(dialog);
  expect(sheetFirstFocus(field, dialog), 'a dialog: as asked').toBe(field);
  document.documentElement.removeAttribute('data-platform');
  expect(sheetFirstFocus(input, sheet), 'the browser: as asked').toBe(input);
});
