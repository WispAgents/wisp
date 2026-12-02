import { expect, test } from 'vitest';
import { pickHolds } from '../src/frame/crew-pick.ts';

const job = (id: string, crew?: string, parent_id?: string) => ({ id, body: crew ? { ext: { 'wisp.crew': { id: crew } } } : {}, ...(parent_id && { parent_id }) });

test('the_rail_pick_holds_over_the_members_own_tasks_and_drops_for_anyone_elses', () => {
  const rows = [job('t1', 'ada'), job('t2', 'bo'), job('t3'), job('sub', undefined, 't1')];
  // keyed or bare, the pick and the task match the member's job
  expect(pickHolds('laptop:ada', 'laptop:t1', rows)).toBe(true);
  expect(pickHolds('ada', 't1', rows)).toBe(true);
  // a subagent run under one of their jobs is theirs too
  expect(pickHolds('laptop:ada', 'laptop:sub', rows)).toBe(true);
  // someone else's job, or a task of your own: the pick goes
  expect(pickHolds('laptop:ada', 'laptop:t2', rows)).toBe(false);
  expect(pickHolds('laptop:ada', 'laptop:t3', rows)).toBe(false);
  // not loaded yet: nothing changes until it is
  expect(pickHolds('laptop:ada', 'laptop:new', rows)).toBe(true);
});
