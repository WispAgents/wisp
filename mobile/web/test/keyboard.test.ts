// The keyboard comes up for a field focused inside New task or a sheet, never for a task's reply box (keyboard.ts, R1-15).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { wantsKeyboard, WRITE_HERE } from '../src/keyboard.ts';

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
