// PromptCard (owner 2026-12-04, the New recipe dialog's option B): a recipe's `{field}`s are drawn as tokens in a mirror
// under the text, cut the same way a recipe asks for them; its bar is made once (a slot read twice made two runner
// pickers, and the one on screen never changed the recipe).
import { expect, test } from 'vitest';
import { render } from 'solid-js/web';
import { fieldRuns, PromptCard } from '../src/composer/PromptCard.tsx';

test('fieldRuns cuts the text into plain runs and {field} tokens, and leaves {{body.ref}} and { } alone', () => {
  expect(fieldRuns('Bump to {version} on {branch}.')).toEqual([
    { text: 'Bump to ', field: false },
    { text: '{version}', field: true },
    { text: ' on ', field: false },
    { text: '{branch}', field: true },
    { text: '.', field: false },
  ]);
  expect(fieldRuns('{{body.ref}} and { } and {1x}').every((r) => !r.field)).toBe(true);
  expect(fieldRuns('')).toEqual([]);
});

test('a PromptCard makes its bar once and marks its fields', () => {
  let made = 0;
  const Chip = () => {
    made += 1;
    return <button type="button">chip</button>;
  };
  const host = document.createElement('div');
  const dispose = render(() => <PromptCard aria-label="Prompt" value="Ship {version}" fields bar={<Chip />} />, host);
  expect(made).toBe(1);
  expect(host.querySelectorAll('button').length).toBe(1);
  expect([...host.querySelectorAll('[data-kit="prc-field"]')].map((m) => m.textContent)).toEqual(['{version}']);
  dispose();
});
