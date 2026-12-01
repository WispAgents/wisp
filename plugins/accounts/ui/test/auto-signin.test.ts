// A signed-out turn's Sign in opens Settings → Agents on that harness and starts its sign-in (grid first run,
// 2026-12-01): only its own CLI sign-in, only while it's known signed out with nothing under way.
import { expect, test } from 'vitest';
import type { HarnessRow, LoginRow } from '../src/types.ts';
import { autoSignIn } from '../src/words.ts';

const h = (more: Partial<HarnessRow> = {}): HarnessRow => ({ id: 'claude', name: 'Claude Code', ord: 0, available: true, models: [], signIn: 'cli', signedIn: false, ...more });
const login = (more: Partial<LoginRow>): LoginRow => ({ agent: 'claude', account: '', state: 'idle', signedIn: false, ...more });

test('a signed-out harness starts its own sign-in', () => {
  expect(autoSignIn(h(), 0, undefined)).toBe(true);
  expect(autoSignIn(h(), 1, login({}))).toBe(true);
  // a sign-in that failed or was cancelled before: the card's Sign in is a fresh ask
  expect(autoSignIn(h(), 0, login({ state: 'cancelled' }))).toBe(true);
});

test('never over a sign-in going, nor when it is signed in or not known signed out', () => {
  expect(autoSignIn(h(), 0, login({ state: 'waiting', url: 'https://x' })), 'one under way').toBe(false);
  expect(autoSignIn(h(), 0, login({ signedIn: true })), 'signed in').toBe(false);
  const { signedIn: _drop, ...unknown } = h();
  expect(autoSignIn(unknown, 0, undefined), 'not known signed out').toBe(false);
});

test('only a harness signed in through its CLI, there, with one account at most', () => {
  expect(autoSignIn(h({ signIn: 'key' }), 0, undefined)).toBe(false);
  const { signedIn: _out, ...gone } = h({ available: false });
  expect(autoSignIn(gone, 0, undefined), 'not found here').toBe(false);
  expect(autoSignIn(h({ brand: 'Claude' }), 2, undefined), 'several accounts: pick one in the pane').toBe(false);
  expect(autoSignIn(h({ brand: 'Claude' }), 1, undefined)).toBe(true);
});
