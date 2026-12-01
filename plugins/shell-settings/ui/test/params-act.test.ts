// A signed-out turn's Sign in opens Settings → Agents with `act: 'signIn'` (grid first run, 2026-12-01): the params
// keep it, so the pane starts that harness's sign-in; anything else is dropped.
import { expect, test } from 'vitest';
import { parseParams } from '../src/nav.ts';

test('act signIn survives parsing; other acts do not', () => {
  expect(parseParams({ pane: 'agents', filter: 'claude', act: 'signIn' })).toEqual({ pane: 'agents', filter: 'claude', act: 'signIn' });
  expect(parseParams({ pane: 'agents', act: 'logout' })).toEqual({ pane: 'agents' });
});
