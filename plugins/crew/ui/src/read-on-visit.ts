// Opening a member's page reads its new reports (owner, 2026-12-03: the crew's "new report" ring stayed after you went
// in and saw them, because only opening each job's own task marked it read). The reports that were new when you came
// in stay marked as new for this visit, so you still see which they are; the ring and the rail's dot go at once.
import { createEffect, createSignal } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { markRead } from './commands.ts';
import type { CrewData } from './data.ts';
import type { SessionRow } from './types.ts';

/** The jobs whose report you haven't read: finished (review) and still unread. */
export const unreadReports = (jobs: readonly Pick<SessionRow, 'id' | 'state' | 'unread'>[]): string[] =>
  jobs.filter((s) => s.state === 'review' && !!s.unread).map((s) => s.id);

/**
 * Mark member `id()`'s unread reports read once per visit, as soon as its jobs are there (a cold start fills the list
 * after the page). Returns whether a job was new when you came in.
 */
export function useReadOnVisit(
  c: PluginClient,
  data: Pick<CrewData, 'sessionKey'>,
  id: () => string | undefined,
  jobs: () => readonly SessionRow[],
): (jobId: string) => boolean {
  const [fresh, setFresh] = createSignal<ReadonlySet<string>>(new Set());
  let visited: string | undefined;
  createEffect(() => {
    const who = id();
    const list = jobs();
    if (!who || visited === who) return;
    if (list.length === 0) {
      setFresh(new Set<string>());
      return;
    }
    visited = who;
    const ids = unreadReports(list);
    setFresh(new Set(ids));
    for (const job of ids) {
      const key = data.sessionKey(job);
      // refused: it stays unread and shows again next time (the shell's toast says why)
      if (key) void c.run(markRead, { key, id: job, unread: false }).catch(() => undefined);
    }
  });
  return (jobId) => fresh().has(jobId);
}
