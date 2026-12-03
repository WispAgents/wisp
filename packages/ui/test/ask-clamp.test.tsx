// Owner 2026-12-03: a long ask (a pasted list of asks) filled a phone's whole screen at the top of the task. Past six lines
// it is cut (the platform look's line clamp on `data-clamp`) with Show all under it, which opens it whole and says Show
// less; a short ask has neither. The browser's look hides the button and draws no cut (app-task.css).
import { expect, test } from 'vitest';
import { mount } from './helpers.tsx';
import { TurnView } from '../src/app/Task.tsx';

const turn = (prompt: string): HTMLElement =>
  mount(() => <TurnView id="t1" prompt={prompt} harness="Claude Code" time="12:00" timeTitle="12:00" acts={[]} actsTitle="Steps" stats={[]} tools={[]} />);

test('a_long_ask_is_cut_with_show_all_which_opens_it_whole_and_a_short_one_is_not', () => {
  const long = turn(['work on the mobile app UI', '- spacing', '- wrapping', '- performance', '- the machines tab', '- selection', '- one more'].join('\n'));
  const text = long.querySelector('[data-kit="ask-text"]');
  const more = long.querySelector<HTMLButtonElement>('[data-kit="ask-more"]');
  expect(text?.hasAttribute('data-clamp')).toBe(true);
  expect(more?.textContent).toBe('Show all');
  more?.click();
  expect(text?.hasAttribute('data-clamp')).toBe(false);
  expect(more?.textContent).toBe('Show less');
  expect(more?.getAttribute('aria-expanded')).toBe('true');
  // by its length too: one long paragraph with no line breaks
  expect(turn('x'.repeat(300)).querySelector('[data-kit="ask-more"]')).not.toBeNull();

  const short = turn('fix the login test');
  expect(short.querySelector('[data-kit="ask-more"]')).toBeNull();
  expect(short.querySelector('[data-kit="ask-text"]')?.hasAttribute('data-clamp')).toBe(false);
});
