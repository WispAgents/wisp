// ToggleChips and ChoiceTiles (ADR-0168): native controls underneath, the state said to readers and marked for CSS.
import { createSignal } from 'solid-js';
import { expect, test } from 'vitest';
import { ChoiceTiles, ToggleChips } from '../src/controls/Choices.tsx';
import { mount } from './helpers.tsx';

test('toggle_chips_say_which_are_in_with_aria_pressed_and_hand_back_the_one_clicked', () => {
  const clicked: string[] = [];
  const host = mount(() => (
    <ToggleChips label="The tasks" items={[{ value: 'a', label: 'Fix the test', on: true }, { value: 'b', label: 'Bump deps', on: false }]} onToggle={(v) => clicked.push(v)} />
  ));
  expect(host.querySelector('[role="group"]')?.getAttribute('aria-label')).toBe('The tasks');
  const chips = [...host.querySelectorAll<HTMLButtonElement>('button')];
  expect(chips.map((b) => b.getAttribute('aria-pressed'))).toEqual(['true', 'false']);
  chips[1]?.click();
  expect(clicked).toEqual(['b']);
});

test('choice_tiles_are_one_radio_group_and_mark_the_picked_tile', () => {
  const [v, setV] = createSignal<string | undefined>('claude');
  const host = mount(() => (
    <ChoiceTiles label="Move them to" value={v()} onChange={setV} options={[{ value: 'claude', label: 'Claude Code', hint: '62% left' }, { value: 'grok', label: 'Grok', hint: 'plan not known' }]} />
  ));
  const radios = [...host.querySelectorAll<HTMLInputElement>('input[type="radio"]')];
  expect(radios.map((r) => r.checked)).toEqual([true, false]);
  expect(new Set(radios.map((r) => r.name)).size).toBe(1);
  radios[1]?.click();
  expect(v()).toBe('grok');
  expect([...host.querySelectorAll('[data-kit="choice-tile"]')].map((x) => x.hasAttribute('data-on'))).toEqual([false, true]);
});
