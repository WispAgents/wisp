// The person's own keys (ADR-0217): recording a press as a combo, clashes, Override and the dispatch with them applied.
import { expect, test } from 'vitest';
import { assign, canonical, candidates, clashes, comboOf, displayCombo, matches, readOverrides, rebind, refOf, type Owned } from '../src/keys.ts';

const press = (k: string, mods: Partial<{ meta: boolean; ctrl: boolean; alt: boolean; shift: boolean }> = {}, code?: string) => ({
  key: k, metaKey: !!mods.meta, ctrlKey: !!mods.ctrl, altKey: !!mods.alt, shiftKey: !!mods.shift, ...(code && { code }),
});
const s = (id: string, keys: string, more: Partial<Owned> = {}): Owned => ({ id, keys, label: id, plugin: 'shell', run: () => {}, ...more });
const idle = { typing: false, overlay: false, focused: undefined, apple: true };

test('a press records as the combo that matches it again', () => {
  const cases: [ReturnType<typeof press>, boolean, string][] = [
    [press('k', { meta: true }), true, 'mod+k'],
    [press('k', { ctrl: true }), false, 'mod+k'],
    [press('k', { ctrl: true }), true, 'ctrl+k'],
    [press('R', { shift: true }), true, 'shift+r'],
    [press('?', { shift: true }), true, '?'],
    [press('å', { alt: true }, 'KeyA'), true, 'alt+a'],
    [press('`', { ctrl: true }, 'Backquote'), true, 'ctrl+`'],
    [press('+', { meta: true }), true, 'mod++'],
    [press(' ', { meta: true }), true, 'mod+space'],
    [press('ArrowUp', { alt: true }), true, 'alt+arrowup'],
    [press('F5'), true, 'f5'],
  ];
  for (const [e, apple, want] of cases) {
    const c = comboOf(e, apple);
    expect(c).toBe(want);
    expect(matches(c ?? '', e, apple)).toBe(true);
  }
});

test('a modifier alone, or ⊞ on a PC, records nothing', () => {
  expect(comboOf(press('Meta', { meta: true }), true)).toBeUndefined();
  expect(comboOf(press('Shift', { shift: true }), true)).toBeUndefined();
  expect(comboOf(press('k', { meta: true }), false)).toBeUndefined();
});

test('the same keys written two ways are one combo on this computer', () => {
  expect(canonical('mod+k', false)).toBe(canonical('ctrl+k', false));
  expect(canonical('mod+k', true)).not.toBe(canonical('ctrl+k', true));
  expect(canonical('Esc', true)).toBe(canonical('escape', true));
  expect(canonical('shift+?', true)).toBe(canonical('?', true));
});

test('a clash is another shortcut on the same keys; Override takes them away', () => {
  const list = [s('done', 'e'), s('archive', 'a'), s('palette', 'mod+k', { when: 'always' })];
  const taken = clashes(list, refOf(list[1]!), 'e', true);
  expect(taken.map((x) => x.id)).toEqual(['done']);
  expect(clashes(list, refOf(list[0]!), 'e', true)).toEqual([]);
  const o = assign({}, 'shell:archive', 'e', 'a', taken.map(refOf), true);
  expect(o).toEqual({ 'shell:archive': 'e', 'shell:done': '' });
  const live = rebind(list, o);
  expect(live.map((x) => `${x.id}=${x.keys}`)).toEqual(['archive=e', 'palette=mod+k']);
  expect(candidates(live, press('e'), idle).map((x) => x.id)).toEqual(['archive']);
  expect(candidates(live, press('a'), idle)).toEqual([]);
});

test('a key put back on its default drops the override', () => {
  expect(assign({ 'shell:done': 'x' }, 'shell:done', 'E', 'e', [], true)).toEqual({});
});

test("a rebound key no longer typed as a letter: a bare key on an 'always' shortcut waits while typing", () => {
  const live = rebind([s('palette', 'mod+k', { when: 'always' })], { 'shell:palette': 'p' });
  expect(live[0]?.when).toBe('idle');
  expect(candidates(live, press('p'), { ...idle, typing: true })).toEqual([]);
  expect(candidates(live, press('p'), idle).map((x) => x.id)).toEqual(['palette']);
  // still 'always' on a chord
  expect(rebind([s('palette', 'mod+k', { when: 'always' })], { 'shell:palette': 'mod+j' })[0]?.when).toBe('always');
});

test("a user plugin may take a wisp key when the person gave it that key", () => {
  const mine = s('mine', 'n', { plugin: 'acme' });
  expect(candidates([mine], press('n'), idle)).toEqual([]);
  expect(candidates(rebind([mine], { 'acme:mine': 'n' }), press('n'), idle).map((x) => x.id)).toEqual(['mine']);
});

test('a hand-edited setting keeps only strings', () => {
  expect(readOverrides({ a: 'e', b: 3, c: null, d: '' })).toEqual({ a: 'e', d: '' });
  expect(readOverrides([])).toEqual({});
  expect(readOverrides(undefined)).toEqual({});
});

test('named keys read as their marks, not their names', () => {
  expect(displayCombo('alt+arrowup', true)).toEqual(['⌥', '↑']);
  expect(displayCombo('mod+space', false)).toEqual(['Ctrl', 'Space']);
  expect(displayCombo('f5', true)).toEqual(['F5']);
});
