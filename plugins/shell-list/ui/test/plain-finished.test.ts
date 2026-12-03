// A finished task in Needs you: its status pill says only what its section says, so it's marked plain and the phone
// apps leave it out (the desktop keeps v1's Finished). A verdict with news (Failed, Blocked, Stopped), an ask and Held
// are never plain.
import { expect, test } from 'vitest';
import { pillsOf } from '../src/model/row.ts';
import type { SessionRow } from '../src/types.ts';

const row = (o: Partial<SessionRow>): SessionRow => ({ id: 's1', title: 'Fix login', agent: 'claude', state: 'review', createdAt: 0, updatedAt: 0, ...o }) as SessionRow;
const status = (o: Partial<SessionRow>) => pillsOf(row(o)).find((p) => p.id === 'status');

test('a_plain_finished_status_pill_is_marked_plain_and_a_verdict_with_news_is_not', () => {
  expect(status({})?.label.key).toBe('shell-list.status.done');
  expect(status({})?.plain).toBe(true);
  for (const s of ['failed', 'blocked', 'stopped', 'partial'] as const) expect(status({ status: s } as Partial<SessionRow>)?.plain, s).toBeUndefined();
  expect(status({ state: 'waiting' })?.plain).toBeUndefined();
});
