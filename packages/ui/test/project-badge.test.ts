// The owner (2026-12-11): a task row's project as two letters in place of its dot.
import { expect, test } from 'vitest';
import { badgeLetters } from '../src/shell-list/badge-letters.ts';

test('two_letters_from_a_project_name', () => {
  expect(badgeLetters('billing-api')).toBe('BA');
  expect(badgeLetters('web_dashboard')).toBe('WD');
  expect(badgeLetters('wisp')).toBe('WI');
  expect(badgeLetters('my cool app')).toBe('MA');
  expect(badgeLetters('x')).toBe('X');
  expect(badgeLetters('--')).toBe('');
  expect(badgeLetters('été-ok')).toBe('ÉO');
});
