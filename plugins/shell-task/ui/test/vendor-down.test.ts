import { expect, test } from 'vitest';
import { hidden, moveTargets, outagesOf, type RowLike } from '../src/vendor-down/model.ts';
import { anyDown } from '../src/vendor-down/gate.ts';

const MIN = 60_000;
const now = 100 * MIN;
const row = (id: string, agent: string, stuck: string | undefined, ago: number, extra: Partial<RowLike> = {}): RowLike => ({
  id,
  title: `Task ${id}`,
  agent,
  updated_at: now - ago * MIN,
  summary: { ...(stuck && { stuck }), endedAt: now - ago * MIN, model: agent === 'codex' ? 'gpt-5.5-codex' : '' },
  ...extra,
});

test('three_tasks_stuck_on_one_harness_inside_half_an_hour_are_an_outage_the_same_rule_as_the_server', () => {
  const rows = [row('a', 'codex', 'capacity', 20), row('b', 'codex', 'server', 5), row('c', 'codex', 'capacity', 1), row('d', 'claude', 'server', 1), row('e', 'claude', 'server', 1), row('f', 'codex', undefined, 1)];
  const o = outagesOf(rows, now);
  expect(o).toHaveLength(1);
  expect(o[0]).toMatchObject({ agent: 'codex', cls: 'capacity', model: 'gpt-5.5-codex', since: now - 20 * MIN, last: now - MIN });
  expect(o[0]?.tasks.map((x) => x.id)).toEqual(['a', 'b', 'c']);
  // 31 minutes old, a subagent's run, an archived task: never counted
  expect(outagesOf([row('a', 'codex', 'capacity', 31), row('b', 'codex', 'server', 5), row('c', 'codex', 'capacity', 1)], now)).toEqual([]);
  expect(outagesOf([row('a', 'codex', 'capacity', 3, { parent_id: 'x' }), row('b', 'codex', 'server', 5), row('c', 'codex', 'capacity', 1)], now)).toEqual([]);
  expect(outagesOf([row('a', 'codex', 'capacity', 3, { archived: true }), row('b', 'codex', 'server', 5), row('c', 'codex', 'capacity', 1)], now)).toEqual([]);
});

test('not_now_hides_it_until_a_task_fails_on_that_harness_again', () => {
  const o = outagesOf([row('a', 'codex', 'capacity', 9), row('b', 'codex', 'capacity', 5), row('c', 'codex', 'capacity', 3)], now)[0];
  if (!o) throw new Error('no outage');
  expect(hidden(o, {})).toBe(false);
  expect(hidden(o, { codex: now - 3 * MIN })).toBe(true);
  expect(hidden(o, { codex: now - 4 * MIN })).toBe(false);
  expect(hidden(o, { claude: now })).toBe(false);
});

test('the_targets_are_other_vendors_only_most_plan_left_first_never_a_spent_one_or_an_unknown_vendor', () => {
  const agents = [
    { id: 'codex', available: true },
    { id: 'claude', available: true },
    // OpenAI's model only: the same vendor, never offered
    { id: 'copilot', available: true, models: [{ id: 'gpt-5' }] },
    { id: 'grok', available: true },
    // its vendor isn't known (no model listed): the server would refuse it
    { id: 'opencode', available: true },
    { id: 'cursor', available: false, models: [{ id: 'claude-sonnet' }] },
  ];
  const plans = {
    claude: [{ account: 'default', windows: [{ used: 0.38, resetsAt: now + 1 }] }],
    grok: [{ account: 'default', windows: [{ used: 0.1, resetsAt: now + 1 }] }],
  };
  const got = moveTargets({ from: 'codex', fromModel: 'gpt-5.5-codex', agents, plans, now });
  expect(got.map((x) => [x.agent, x.vendor, x.left])).toEqual([
    ['grok', 'xai', expect.closeTo(0.9, 6)],
    ['claude', 'anthropic', expect.closeTo(0.62, 6)],
  ]);
  // claude's plan spent: it drops out
  const spent = { claude: [{ account: 'default', windows: [{ used: 1, resetsAt: now + 1 }] }] };
  expect(moveTargets({ from: 'codex', fromModel: '', agents, plans: spent, now }).map((x) => x.agent)).toEqual(['grok']);
});

test('the gate opens only on 3 stuck rows of one harness, never counting subtasks or archived ones', () => {
  const three = [row('a', 'codex', 'capacity', 1), row('b', 'codex', 'server', 2), row('c', 'codex', 'auth', 3)];
  expect(anyDown(three)).toBe(true);
  expect(anyDown([...three.slice(0, 2), row('c', 'claude', 'capacity', 3)])).toBe(false);
  expect(anyDown([...three.slice(0, 2), row('c', 'codex', 'capacity', 3, { archived: true })])).toBe(false);
  expect(anyDown([...three.slice(0, 2), row('c', 'codex', 'capacity', 3, { parent_id: 'p' })])).toBe(false);
  expect(anyDown([...three.slice(0, 2), row('c', 'codex', undefined, 3)])).toBe(false);
});
