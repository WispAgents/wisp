// Whether New task's harness is signed out (grid first run, 2026-12-01): a fresh box's Claude Code reads signed out
// only in wisp.accounts' rows (its detect never says), so Home reads those too.
import { expect, test } from 'vitest';
import { signInBefore } from '../src/frame/sign-in-before.ts';
import { signedOutOf, type HarnessTopicRow } from '../src/frame/runner.ts';

const rt = (id: string, signedIn?: boolean): HarnessTopicRow => ({ id, ord: 0, state: 'installed', agent: { id, name: id, available: true, models: [], efforts: [], ...(signedIn !== undefined && { signedIn }) } });

test('signed out as wisp.accounts or the runtime last said, its own login winning', () => {
  const out = signedOutOf([{ id: 'cursor', signedIn: false }], [{ agent: 'claude', account: '', signedIn: false }, { agent: 'opencode', account: '', signedIn: true }], [rt('grok', false), rt('opencode')]);
  expect([...out].sort()).toEqual(['claude', 'cursor', 'grok']);
});

test('a login that came back signed in clears it; an account’s own login never counts', () => {
  expect(signedOutOf([{ id: 'claude', signedIn: false }], [{ agent: 'claude', account: '', signedIn: true }], []).has('claude')).toBe(false);
  expect(signedOutOf([], [{ agent: 'codex', account: 'w1', signedIn: false }], []).has('codex')).toBe(false);
  expect(signedOutOf([], [{ agent: 'claude', account: '', signedIn: null }], []).size).toBe(0);
});

test('a follow-up moved to a signed-out harness offers its sign-in first, once', () => {
  const out = new Set(['claude']);
  expect(signInBefore('claude', out, { agent: 'opencode' })).toBe('claude');
  expect(signInBefore('opencode', out, { agent: 'opencode' })).toBe('');
  const failed = { 'wisp.runtime': { authFailed: true } };
  expect(signInBefore('claude', out, { agent: 'claude', ext: failed })).toBe('');
  expect(signInBefore('claude', out, { agent: 'codex', ext: failed })).toBe('claude');
});

test("the runtime's settled word stands over a login's own status: a key or another provider runs it", () => {
  const login = [{ agent: 'codex', account: '', signedIn: false }];
  expect(signedOutOf([], login, [rt('codex')]).has('codex')).toBe(false);
  expect(signedOutOf([], login, [rt('codex', false)]).has('codex')).toBe(true);
  expect(signedOutOf([], login, [{ ...rt('codex'), state: 'checking' }]).has('codex')).toBe(true);
});
