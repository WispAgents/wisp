// How a subagent stands (subagent-state.ts): a run that failed, hit a limit or found its harness signed out never reads
// Done (the Codex reviewer of the BYOC task, 2026-12-08: status "blocked", halt "signedOut", shown as Done).
import { expect, test } from 'vitest';
import { subagentState } from '../src/subagent-state.ts';

test('each way a subagent can stand', () => {
  const of = (state: string, summary?: Record<string, unknown>) => {
    const s = subagentState(state, summary);
    return [s.outcome, s.tone, s.running, s.live];
  };
  expect(of('running')).toEqual(['working', 'accent', true, true]);
  expect(of('waiting')).toEqual(['asking', 'warn', true, false]);
  expect(of('review', { status: 'blocked', halt: 'signedOut' })).toEqual(['signedOut', 'warn', false, false]);
  expect(of('review', { status: 'blocked', halt: 'limit' })).toEqual(['limit', 'warn', false, false]);
  expect(of('review', { status: 'blocked', halt: 'refused' })).toEqual(['refused', 'bad', false, false]);
  expect(of('review', { status: 'blocked', halt: 'failed' })).toEqual(['failed', 'bad', false, false]);
  expect(of('review', { status: 'error' })).toEqual(['failed', 'bad', false, false]);
  expect(of('review', { status: 'blocked' })).toEqual(['blocked', 'warn', false, false]);
  expect(of('review', { status: 'partial', stopped: true })).toEqual(['stopped', 'neutral', false, false]);
  expect(of('review', { status: 'partial' })).toEqual(['partial', 'warn', false, false]);
  expect(of('review', { status: 'done' })).toEqual(['done', 'good', false, false]);
  expect(of('done')).toEqual(['done', 'good', false, false]);
});
