// A subtask's head shows the tasks above it (frame/lineage.ts), root first, each a click away.
import { expect, test } from 'vitest';
import { MAX_DEPTH, lineageOf } from '../src/frame/lineage.ts';

type Row = { readonly parent_id?: string | null; readonly title: string };
const reader = (rows: Record<string, Row>) => (key: string): Row | undefined => rows[key];

test('a_subtasks_head_lists_its_lead_and_the_leads_lead_root_first', () => {
  const read = reader({
    'p:root': { title: 'Ship v2', parent_id: null },
    'p:mid': { title: 'Audit sync', parent_id: 'root' },
    'p:leaf': { title: 'Fix the outbox', parent_id: 'mid' },
  });
  expect(lineageOf('p:leaf', read)).toEqual([
    { key: 'p:root', title: 'Ship v2' },
    { key: 'p:mid', title: 'Audit sync' },
  ]);
  expect(lineageOf('p:mid', read)).toEqual([{ key: 'p:root', title: 'Ship v2' }]);
  expect(lineageOf('p:root', read)).toEqual([]);
});

test('a_lead_this_computer_cannot_see_ends_the_lineage_and_a_loop_never_spins', () => {
  expect(lineageOf('p:leaf', reader({ 'p:leaf': { title: 'x', parent_id: 'gone' } }))).toEqual([]);
  const loop = reader({ 'p:a': { title: 'A', parent_id: 'b' }, 'p:b': { title: 'B', parent_id: 'a' } });
  expect(lineageOf('p:a', loop)).toEqual([{ key: 'p:b', title: 'B' }]);
});

test('a_very_deep_chain_keeps_its_nearest_ancestors', () => {
  const rows: Record<string, Row> = {};
  for (let i = 0; i < 20; i++) rows[`p:t${i}`] = { title: `T${i}`, parent_id: i === 0 ? null : `t${i - 1}` };
  const up = lineageOf('p:t19', reader(rows));
  expect(up).toHaveLength(MAX_DEPTH);
  expect(up.at(-1)).toEqual({ key: 'p:t18', title: 'T18' });
});
