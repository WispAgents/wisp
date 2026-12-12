// The owner (2026-12-12): a task whose agent attached a CI run to wait on (`wisp_run`, a release) and ended its turn sat
// in Needs you while the run went on. Nothing was the user's to do: it is in Scheduled, its row says what it waits on,
// and once the run ended and woke it (or it asks you something) it is back where its state says.
import { expect, test } from 'vitest';
import { awaitsRun } from '@wisp/shell/pure';
import { isScheduled, needsYou, sections, type Keyed } from '../src/model/sections.ts';
import { signature } from '../src/model/placement.ts';
import { rowView, subOf } from '../src/model/row.ts';
import type { EntityKey, SessionRow } from '../src/types.ts';

const run = (o: Record<string, unknown> = {}) => ({ workflow: 'release', number: 232, attempt: 1, status: 'in_progress', wake: true, woke: 0, ...o });
const row = (id: string, o: Partial<SessionRow> = {}): Keyed => ({
  key: `local:${id}` as EntityKey,
  s: { id, title: id, agent: 'claude', state: 'review', createdAt: 1, updatedAt: 1, unread: true, status: 'done', runs: [run()], ...o } as SessionRow,
});

test('a_task_waiting_on_its_run_is_scheduled_not_needs_you', () => {
  for (const o of [{}, { runs: [run({ status: 'queued' })] }, { runs: [], waits: [{ number: 1510 }] }, { runs: [run({ status: 'completed', conclusion: 'success' })] }]) {
    const k = row('wait', o);
    expect(isScheduled(k.s)).toBe(true);
    expect(needsYou(k.s)).toBe(false);
    const sec = sections([k]);
    expect(sec.scheduled.map((e) => e.key)).toEqual(['local:wait']);
    expect(sec.needs).toEqual([]);
  }
});

test('a_run_that_woke_it_or_isnt_awaited_leaves_it_in_needs_you', () => {
  const cases: [string, Partial<SessionRow>][] = [
    ['woke', { runs: [run({ status: 'completed', woke: 1 })] }],
    ['followed', { runs: [run({ wake: false })] }],
    ['asks', { asks: true }],
    ['blocked', { status: 'blocked' }],
    ['none', { runs: [] }],
  ];
  for (const [id, o] of cases) {
    const k = row(id, o);
    expect(isScheduled(k.s), id).toBe(false);
    expect(sections([k]).needs.map((e) => e.key), id).toEqual([`local:${id}`]);
  }
  // a rerun attempt it hasn't been told of yet still holds it
  expect(awaitsRun({ runs: [run({ status: 'completed', attempt: 2, woke: 1 })] })).toBe(true);
});

test('its_row_says_what_it_waits_on_with_no_time_ahead', () => {
  const ctx = { split: false, open: false, swipes: false, agents: new Map(), here: 'here' } as unknown as Parameters<typeof subOf>[1];
  expect(subOf(row('r').s, ctx)?.text).toEqual({ key: 'shell-list.later.run', vars: { name: 'release', n: 232 } });
  expect(subOf(row('p', { runs: [], waits: [{ number: 1510 }] }).s, ctx)?.text).toEqual({ key: 'shell-list.later.checks', vars: { n: 1510 } });
  expect(rowView(row('r').s, ctx).time).toEqual({ kind: 'ago', at: 1 });
});

test('the_run_ending_changes_the_rows_placement', () => {
  const s = row('a').s;
  expect(signature({ ...s, runs: [run({ status: 'completed', woke: 1 })] })).not.toBe(signature(s));
});
