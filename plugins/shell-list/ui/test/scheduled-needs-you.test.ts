// The owner (2026-12-06): a task whose agent scheduled a check-in (`resume_later`) but also needs you to do something
// (its report asks, says blocked, or stopped short) sat in Scheduled, out of sight. It is in Needs you, with its
// check-in still on its row. One that finished and only waits on its check-in stays in Scheduled.
import { expect, test } from 'vitest';
import { reportNeedsYou } from '@wisp/shell/pure';
import { isScheduled, needsYou, sections, type Keyed } from '../src/model/sections.ts';
import { signature } from '../src/model/placement.ts';
import type { EntityKey, SessionRow } from '../src/types.ts';

const checkIn = [{ id: 'l1', at: 5_000, text: 'check CI' }];
const row = (id: string, o: Partial<SessionRow> = {}): Keyed => ({
  key: `local:${id}` as EntityKey,
  s: { id, title: id, agent: 'claude', state: 'review', createdAt: 1, updatedAt: 1, later: checkIn, asks: false, status: 'done', ...o } as SessionRow,
});

test('a_finished_task_with_only_a_check_in_ahead_stays_in_scheduled', () => {
  for (const o of [{}, { unread: true }, { status: 'partial' as const }, { status: 'info' as const }]) {
    const k = row('quiet', o);
    expect(isScheduled(k.s)).toBe(true);
    expect(needsYou(k.s)).toBe(false);
    const sec = sections([k]);
    expect(sec.scheduled.map((e) => e.key)).toEqual(['local:quiet']);
    expect(sec.needs).toEqual([]);
  }
});

test('a_task_with_a_check_in_ahead_that_needs_you_is_in_needs_you', () => {
  const loud: [string, Partial<SessionRow>][] = [
    ['asks', { asks: true }],
    ['blocked', { status: 'blocked' }],
    ['limit', { halt: 'limit' }],
    ['refused', { halt: 'refused' }],
    ['signedOut', { halt: 'signedOut' }],
  ];
  for (const [id, o] of loud) {
    const k = row(id, o);
    expect(isScheduled(k.s), id).toBe(false);
    // the dots and the tab title count it while its report is unread, as any finished task's
    expect(needsYou({ ...k.s, unread: true }), id).toBe(true);
    const sec = sections([k]);
    expect(sec.needs.map((e) => e.key), id).toEqual([`local:${id}`]);
    expect(sec.scheduled, id).toEqual([]);
  }
});

test('a_done_or_held_task_keeps_its_own_rules', () => {
  // marked done by you: Scheduled while a follow-up is ahead, whatever its last report said
  expect(isScheduled(row('done', { state: 'done', asks: true }).s)).toBe(true);
  // a reminder only (no follow-up of the agent's): never Scheduled, asking or not
  expect(isScheduled(row('remind', { later: [{ id: 'r', at: 5_000, text: 'x', remind: true }] }).s)).toBe(false);
});

test('the_report_needing_you_changes_the_rows_placement', () => {
  const s = row('a').s;
  expect(signature({ ...s, asks: true })).not.toBe(signature(s));
  expect(signature({ ...s, status: 'blocked' })).not.toBe(signature(s));
  expect(signature({ ...s, halt: 'limit' })).not.toBe(signature(s));
  expect(signature({ ...s, status: 'partial' })).toBe(signature(s));
});

test('report_needs_you_reads_the_runtime_summary_fields', () => {
  expect(reportNeedsYou(undefined)).toBe(false);
  expect(reportNeedsYou({ asks: false, status: 'done', halt: '' })).toBe(false);
  expect(reportNeedsYou({ asks: true })).toBe(true);
  expect(reportNeedsYou({ status: 'blocked' })).toBe(true);
  expect(reportNeedsYou({ halt: 'failed' })).toBe(true);
});
