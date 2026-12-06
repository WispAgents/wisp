// R5-02: a phone's footer chip says each act in words (tb-w; the count tb-n is hidden, platform/android.css, ios.css).
// An act with no title (the shell's "Activity" when the turn did nothing countable) left that word empty: the chip was a
// bare ›. It says the act's text then.
import { expect, test } from 'vitest';
import { mount } from './helpers.tsx';
import { TurnView } from '../src/app/Task.tsx';
import type { TrailItem } from '../src/app/TurnView.tsx';

const words = (acts: readonly TrailItem[]): string[] => {
  const host = mount(() => <TurnView id="t1" prompt="fix it" harness="Claude Code" time="12:00" timeTitle="12:00" acts={acts} actsTitle="Steps" stats={[]} tools={[]} />);
  return [...host.querySelectorAll('[data-kit="tb-acts"] [data-kit="tb-w"]')].map((e) => e.textContent ?? '');
};

test('phone_footer_chip_of_an_act_without_a_title_says_its_text_not_a_bare_chevron', () => {
  expect(words([{ text: 'Activity' }])).toEqual(['Activity']);
});

test('phone_footer_chip_of_an_act_with_a_title_still_says_its_title', () => {
  expect(words([{ icon: 'read', text: '1', title: '1 read' }])).toEqual(['1 read']);
});
