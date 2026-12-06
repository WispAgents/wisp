// The keyboard comes up for a field focused inside New task or a sheet, never for a task's reply box (keyboard.ts, R1-15).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { followKeyboard, wantsKeyboard, WRITE_HERE } from '../src/keyboard.ts';

const el = (tagName: string, inside: boolean, more: Record<string, unknown> = {}) => ({ tagName, closest: (sel: string) => (sel === WRITE_HERE && inside ? {} : null), ...more });

test('a text field in New task, a sheet or a dialog asks for the keyboard', () => {
  assert.equal(wantsKeyboard(el('TEXTAREA', true)), true);
  assert.equal(wantsKeyboard(el('INPUT', true, { type: 'password' })), true);
  assert.equal(wantsKeyboard(el('INPUT', true)), true);
});

test('outside them, or not a text field, or read-only: no keyboard', () => {
  assert.equal(wantsKeyboard(el('TEXTAREA', false)), false);
  assert.equal(wantsKeyboard(el('INPUT', true, { type: 'checkbox' })), false);
  assert.equal(wantsKeyboard(el('BUTTON', true)), false);
  assert.equal(wantsKeyboard(el('TEXTAREA', true, { readOnly: true })), false);
  assert.equal(wantsKeyboard(null), false);
});

// Leftover of R2-12: the bottom bar hid under every Android dialog, keyboard or not; now only while the keyboard is up.
test('the_keyboard_counts_as_up_only_when_the_page_shrinks_well_under_its_tallest_and_a_turn_starts_again', () => {
  let fn: (() => void) | undefined;
  const w = { innerWidth: 412, innerHeight: 860, addEventListener: (_t: 'resize', f: () => void) => void (fn = f), removeEventListener: () => void (fn = undefined) };
  const marks: boolean[] = [];
  const stop = followKeyboard(w, (up) => marks.push(up));
  const resize = (width: number, height: number): void => {
    w.innerWidth = width;
    w.innerHeight = height;
    fn?.();
  };
  resize(412, 830); // a bar came: not the keyboard
  resize(412, 500); // the keyboard
  resize(412, 520); // its suggestions strip went
  resize(412, 860); // gone
  resize(915, 380); // turned to landscape: a new width, its own tallest
  resize(915, 200); // the keyboard in landscape
  assert.deepEqual(marks, [true, false, true]);
  stop();
  assert.equal(fn, undefined);
});
