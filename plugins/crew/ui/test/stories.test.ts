// The phone Crew tab's order (stories.ts): each member's state from its jobs, the order (waiting on you, then an
// unread report, then working, then idle), and a member's Next line.
import { expect, test } from 'vitest';
import { memberState } from '../src/rules/feed.ts';
import { t } from '../src/i18n.ts';
import type { State } from '../src/model.ts';
import { nextLine, ringOf, storyOrder } from '../src/stories.ts';
import type { SessionRow } from '../src/types.ts';
import { orgOpen, orgParams } from '../src/org-params.ts';

const say = t as never;
const job = (id: string, crew: string, extra: Partial<SessionRow> = {}): SessionRow =>
  ({ id, title: id, agent: 'claude', cwd: '', state: 'running', createdAt: 1, updatedAt: 1, crew: { id: crew, job: 'task' }, ...extra }) as SessionRow;
const stateOf = (id: string, jobs: SessionRow[], paused = false): State => memberState({ id, paused }, jobs);

test('ring_state_comes_from_the_members_jobs_ask_then_unread_report_then_working_then_idle', () => {
  expect(ringOf(stateOf('a', [job('j1', 'a', { state: 'waiting' }), job('j2', 'a')]))).toBe('wait');
  expect(ringOf(stateOf('a', [job('j1', 'a', { state: 'review', unread: true }), job('j2', 'a')]))).toBe('report');
  expect(ringOf(stateOf('a', [job('j1', 'a')]))).toBe('work');
  // a job still starting up is work too (the Starting up card)
  expect(ringOf(stateOf('a', [job('j1', 'a', { pending: true })]))).toBe('work');
  // a report you read, or one saved for later, is no ping
  expect(ringOf(stateOf('a', [job('j1', 'a', { state: 'review', unread: false })]))).toBe('idle');
  expect(ringOf(stateOf('a', [job('j1', 'a', { state: 'review', unread: true, forLater: { at: 1 } })]))).toBe('idle');
  expect(ringOf(stateOf('a', []))).toBe('idle');
});

test('ring_order_is_waiting_then_unread_report_then_working_then_idle_keeping_the_crews_rank_within_each', () => {
  const ranked = ['idle1', 'work1', 'report', 'wait', 'idle2', 'work2'].map((id) => ({ id }));
  const states = new Map<string, State>([
    ['idle1', stateOf('idle1', [])],
    ['work1', stateOf('work1', [job('a', 'work1')])],
    ['report', stateOf('report', [job('b', 'report', { state: 'review', unread: true })])],
    ['wait', stateOf('wait', [job('c', 'wait', { state: 'waiting' })])],
    ['idle2', stateOf('idle2', [])],
    ['work2', stateOf('work2', [job('d', 'work2')])],
  ]);
  expect(storyOrder(ranked, states).map((m) => m.id)).toEqual(['wait', 'report', 'work1', 'work2', 'idle1', 'idle2']);
  // a member the states don't know yet is idle, never dropped
  expect(storyOrder([{ id: 'new' }, ...ranked], states).map((m) => m.id).at(-1)).toBe('idle2');
  expect(storyOrder([{ id: 'new' }], new Map()).map((m) => m.id)).toEqual(['new']);
});

test('the_next_card_says_when_it_looks_again_else_its_schedule_and_paused_says_so', () => {
  const c = { t: say, now: 100, when: () => '18:00' };
  expect(nextLine({ cron: '', on: [], paused: false, wakeAt: 200 }, c)).toBe('Check-in at 18:00');
  expect(nextLine({ cron: '0 * * * *', on: [], paused: false, wakeAt: null }, c)).toBe(t('wisp.crew.cadence.hourly'));
  expect(nextLine({ cron: '0 * * * *', on: [], paused: true, wakeAt: 200 }, c)).toBe('Paused');
});

// QA round 2 #3: the Org bubble opened the Crew view bare, which on a phone is the members list; the chart is the Org
// view with `{ chart: true }` (the Crew tab's own Org button). The browser draws the chart either way.
test('the_org_bubble_opens_the_org_chart', () => {
  expect(orgOpen()).toEqual({ t: 'openView', id: 'crew.org', params: { chart: true } });
  expect(orgParams(orgOpen().params)).toEqual({ chart: true });
});
