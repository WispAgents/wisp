// The phone Crew tab's order (CrewPhone.tsx) and a member's Next line (phone.ts). Pure, over the crew's own data
// (data.ts: members and their jobs from the `crew` and `list` topics).
import { cadenceText, type State, type T } from './model.ts';
import type { Member } from './types.ts';
import './i18n/lazy.ts';

/** A ring: waiting on you (an open ask or approval), a report you haven't read, working, idle. */
export type Ring = 'wait' | 'report' | 'work' | 'idle';

export const ringOf = (st: State): Ring => (st.asks ? 'wait' : st.unread > 0 ? 'report' : st.live.length > 0 ? 'work' : 'idle');

const RANK: Readonly<Record<Ring, number>> = { wait: 0, report: 1, work: 2, idle: 3 };

/** Waiting on you first, then an unread report, then working, then idle; within one, the crew's own rank (rankCrew). */
export function storyOrder<M extends { readonly id: string }>(ranked: readonly M[], states: ReadonlyMap<string, State>): M[] {
  const ring = (m: M): number => {
    const st = states.get(m.id);
    return st ? RANK[ringOf(st)] : RANK.idle;
  };
  return ranked
    .map((m, i) => ({ m, i, r: ring(m) }))
    .sort((a, b) => a.r - b.r || a.i - b.i)
    .map((x) => x.m);
}

/** The Next card: when it looks again, else its schedule in words; paused says so. */
export function nextLine(m: Pick<Member, 'cron' | 'on' | 'paused' | 'wakeAt'>, c: { readonly t: T; readonly now: number; readonly when: (at: number) => string }): string {
  if (m.paused) return c.t('wisp.crew.status.paused');
  if (m.wakeAt && m.wakeAt > c.now) return c.t('wisp.crew.stories.checkinAt', { when: c.when(m.wakeAt) });
  return cadenceText(m, c.t);
}
