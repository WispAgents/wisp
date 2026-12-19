import { expect, test } from 'vitest';
import { delegationRows, delegationTime, delegationsOf, handoffNames, handoffOpens, handoffRecords, handoffTally, handoffTime } from '../src/cards/delegations.ts';
import type { TurnDoc } from '../src/cards/model.ts';

const STRINGS: Readonly<Record<string, string>> = {
  'shell-task.delegations.working': 'Working',
  'shell-task.delegations.asking': 'Asking',
  'shell-task.delegations.done': 'Done',
  'shell-task.delegations.failed': 'Failed',
  'shell-task.delegations.stopped': 'Stopped',
  'shell-task.delegations.signedOut': 'Signed out',
  'shell-task.delegations.blocked': 'Blocked',
};
const t = (key: string): string => STRINGS[key] ?? key;
const harnessName = (id: string): string => ({ claude: 'Claude Code', codex: 'Codex' }[id] ?? id);

test('delegationsOf joins turn delegations with live child session rows', () => {
  const turn: TurnDoc = {
    id: 't1',
    idx: 0,
    status: 'running',
    ext: {
      'wisp.runtime': {
        delegations: [
          { name: 'codex', sessionId: 'c1', agent: 'codex', model: 'gpt-5.4', startedAt: 1000 },
          { name: 'reviewer', sessionId: 'c2', agent: 'claude', model: 'sonnet', startedAt: 1100 },
          { name: 'devbox-codex', sessionId: 'devbox|c3', agent: 'codex', startedAt: 1200, place: 'Devbox' },
        ],
      },
    },
  };
  const sessions = [
    { id: 'local:c1', state: 'running', agent: 'codex', summary: { model: 'gpt-5.4', live: 'Running tests', startedAt: 1050 } },
    { id: 'local:c2', state: 'done', agent: 'claude', summary: { model: 'sonnet', preview: 'LGTM, 0 issues', startedAt: 1100, endedAt: 4100 } },
  ];
  const rows = delegationsOf(turn, sessions, harnessName, t);
  expect(rows).toEqual([
    {
      id: 'c1',
      name: 'codex',
      agent: 'codex',
      line: 'Codex · gpt-5.4 — Running tests',
      // what it does now, for the hand-off's folded line (QA #15)
      doing: 'Running tests',
      outcome: 'working',
      status: 'Working',
      tone: 'accent',
      live: true,
      running: true,
      openable: true,
      startedAt: 1050,
    },
    {
      id: 'c2',
      name: 'reviewer',
      agent: 'claude',
      line: 'Claude Code · sonnet — LGTM, 0 issues',
      outcome: 'done',
      status: 'Done',
      tone: 'good',
      live: false,
      running: false,
      openable: true,
      startedAt: 1100,
      endedAt: 4100,
    },
    {
      id: 'devbox|c3',
      name: 'devbox-codex',
      agent: 'codex',
      line: 'Codex',
      outcome: 'working',
      status: 'Working',
      tone: 'accent',
      live: true,
      running: true,
      openable: false,
      place: 'Devbox',
      startedAt: 1200,
    },
  ]);
  expect(delegationTime(rows[0]!, 3050)).toBe(2000);
  expect(delegationTime(rows[1]!, 9000)).toBe(3000);
});

test('delegationsOf deduplicates repeated sessionIds and returns empty when none exist', () => {
  const empty: TurnDoc = { id: 't0', idx: 0, status: 'done' };
  expect(delegationsOf(empty, [], harnessName, t)).toEqual([]);

  const dup: TurnDoc = {
    id: 't1',
    idx: 0,
    status: 'done',
    ext: {
      'wisp.runtime': {
        delegations: [
          { name: 'codex', sessionId: 'c1', agent: 'codex', startedAt: 1000 },
          { name: 'codex', sessionId: 'c1', agent: 'codex', startedAt: 2000 },
        ],
      },
    },
  };
  expect(delegationsOf(dup, [], harnessName, t)).toHaveLength(1);
});

test('a subagent whose run failed or found its harness signed out never reads Done', () => {
  // the BYOC review's Codex child (2026-12-08): state review, status blocked, halt signedOut; the card said Done
  const turn: TurnDoc = { id: 't1', idx: 0, status: 'done', ext: { 'wisp.runtime': { delegations: [
    { name: 'cloud-byoc-reviewer', sessionId: 'c1', agent: 'codex', startedAt: 1000 },
    { name: 'arch', sessionId: 'c2', agent: 'claude', startedAt: 1000 },
    { name: 'crash', sessionId: 'c3', agent: 'claude', startedAt: 1000 },
  ] } } };
  const sessions = [
    { id: 'local:c1', state: 'review', agent: 'codex', summary: { status: 'blocked', halt: 'signedOut', preview: "Codex isn't signed in here." } },
    { id: 'local:c2', state: 'review', agent: 'claude', summary: { status: 'blocked' } },
    { id: 'local:c3', state: 'review', agent: 'claude', summary: { status: 'blocked', halt: 'failed' } },
  ];
  expect(delegationsOf(turn, sessions, harnessName, t).map((r) => [r.outcome, r.status, r.tone])).toEqual([
    ['signedOut', 'Signed out', 'warn'],
    ['blocked', 'Blocked', 'warn'],
    ['failed', 'Failed', 'bad'],
  ]);
});

test('handoffNames reads the step runtime writes and nothing else', () => {
  expect(handoffNames('Delegated to a, b on Studio')).toEqual(['a', 'b on Studio']);
  expect(handoffNames('Delegated to ')).toBeUndefined();
  expect(handoffNames('Agent: review the diff')).toBeUndefined();
});

test('a hand-off step finds its own records by name and time, across the lead turns', () => {
  // turn 1 handed off a and b at 1000, then b again at 50_000 (a second step); the still-owed b moved to turn 2
  const t1: TurnDoc = { id: 't1', idx: 0, status: 'done', ext: { 'wisp.runtime': { delegations: [
    { name: 'a', sessionId: 'a1', startedAt: 1000 },
    { name: 'b', sessionId: 'b1', startedAt: 1000 },
  ] } } };
  const t2: TurnDoc = { id: 't2', idx: 1, status: 'running', ext: { 'wisp.runtime': { delegations: [
    { name: 'b', sessionId: 'b2', startedAt: 50_000 },
    { name: 'x', sessionId: 'x1', place: 'Studio', startedAt: 50_000 },
  ] } } };
  const first = handoffRecords({ label: 'Delegated to a, b', t: 1004 }, [t1, t2], 't1');
  expect(first.map((x) => x.rec.sessionId)).toEqual(['a1', 'b1']);
  const second = handoffRecords({ label: 'Delegated to b, x on Studio', t: 50_003 }, [t1, t2], 't1');
  expect(second.map((x) => [x.rec.sessionId, x.turnStatus])).toEqual([['b2', 'running'], ['x1', 'running']]);
  // a step long after every record (another task's, a restart): none
  expect(handoffRecords({ label: 'Delegated to a', t: 900_000 }, [t1, t2], 't1')).toEqual([]);
  // a step without a time reads its own turn's records only
  expect(handoffRecords({ label: 'Delegated to b' }, [{ ...t1, ext: { 'wisp.runtime': { delegations: [{ name: 'b', sessionId: 'b9' }] } } }, t2], 't1').map((x) => x.rec.sessionId)).toEqual(['b9']);
});

test('the closed step says how they stand, worst first, opens while one works or needs a look, and times the longest', () => {
  const rec = (name: string, startedAt: number) => ({ rec: { name, sessionId: name, startedAt }, turnStatus: 'done', turnId: 't1' });
  const sessions = [
    { id: 'a', state: 'review', summary: { startedAt: 1000, endedAt: 7000 } },
    { id: 'b', state: 'review', summary: { status: 'failed', startedAt: 1000, endedAt: 2000 } },
    { id: 'c', state: 'running', summary: { startedAt: 1000 } },
  ];
  const all = delegationRows([rec('a', 1000), rec('b', 1000), rec('c', 1000)], sessions, harnessName, t);
  expect(handoffTally(all).map((x) => [x.outcome, x.n])).toEqual([['failed', 1], ['working', 1], ['done', 1]]);
  expect(handoffOpens(all)).toBe(true);
  expect(handoffTime(all, 20_000)).toBe(19_000);
  const done = delegationRows([rec('a', 1000)], sessions, harnessName, t);
  expect(handoffOpens(done)).toBe(false);
  expect(handoffTime(done, 20_000)).toBe(6000);
});
