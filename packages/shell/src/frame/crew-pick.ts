// The rail's pick and the open task (v1 crew.js reveal: "a task the rail's pick hides: the pick goes"): a task opened
// while a member is picked keeps the pick when it's one of their jobs (or a subagent run under one), and drops it when
// it isn't, so the rail, the list and the tint never say someone else's name over it. DOM-free.
import type { SessionRow } from '../rows.ts';
import { crewOf } from './rows-view.ts';

const bare = (id: string): string => id.slice(id.indexOf(':') + 1);

/** Whether the open task `taskKey` stays under `pick`: true while its row isn't known yet (nothing flashes on a load). */
export function pickHolds(pick: string, taskKey: string, rows: readonly Pick<SessionRow, 'id' | 'body' | 'parent_id'>[]): boolean {
  const s = rows.find((r) => r.id === bare(taskKey) || r.id === taskKey);
  if (!s) return true;
  const who = bare(pick);
  if (crewOf(s) === who) return true;
  const lead = s.parent_id ? rows.find((r) => r.id === s.parent_id) : undefined;
  return !!lead && crewOf(lead) === who;
}
