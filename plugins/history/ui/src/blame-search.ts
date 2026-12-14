// ⌘K's "who changed this" (owner, 2026-12-14): a file, a line, a PR or a commit typed in ⌘K lists the tasks behind it,
// each saying what it did there ("Created PR #1539", "Edited this file · 40 lines"). `history.blame` answers from the
// repo's saved tasks (.wisp/) and from the tasks this computer ran (its PRs, trailers), in every project at once.
import { defineCommand, entityKey, type EntityKey, type PeerId } from '@wisp/client';
import { projectList, type PaletteContext, type PaletteItem } from '@wisp/shell';
import { REPO_VIEW } from './views.ts';
import type { BlameTarget } from './blame-target.ts';
import { didWhat, say, type BlameAnswer } from './blame-words.ts';
import './i18n/lazy.ts';

const blame = defineCommand<{ peer: PeerId; repo: string; target: string }, BlameAnswer>({
  id: 'history.blame',
  owner: (a) => a.peer,
  wire: ({ peer: _p, ...a }) => a,
  optimistic: 'none',
  pending: 'who changed it',
});

/** At most this many projects are asked at once: one `git blame` each. */
const MAX_REPOS = 8;

/** The tasks behind `q` in each project, one row per task (the first project that names it). */
export async function blameItems(q: BlameTarget, ctx: PaletteContext, signal: AbortSignal): Promise<PaletteItem[]> {
  const c = ctx.client;
  const projects = projectList(c.entities.list<unknown>('project')(), [], c.entities.keys('project')())
    .filter((p) => !!p.path)
    .slice(0, MAX_REPOS);
  const sessions = new Set<string>(c.entities.keys('session')());
  const answers = await Promise.all(
    projects.map((p) => {
      const peer = (p.peer || c.home) as PeerId;
      return c
        .run(blame, { peer, repo: p.path, target: q.target })
        .then((a) => ({ p, peer, a }))
        .catch(() => undefined);
    }),
  );
  if (signal.aborted) return [];
  const seen = new Set<string>();
  const out: PaletteItem[] = [];
  for (const r of answers) {
    if (!r) continue;
    for (const card of r.a.tasks ?? []) {
      if (seen.has(card.task)) continue;
      seen.add(card.task);
      const key = entityKey(r.peer, card.task) as EntityKey;
      // a task this computer has opens as itself; one only the repo holds opens its saved report
      const here = card.local === true || sessions.has(key);
      const where = here ? say('history.blame.here') : say('history.blame.saved');
      out.push({
        id: `history.blame:${card.task}`,
        group: say('history.blame.group'),
        label: card.title || card.task.slice(0, 12),
        sub: [didWhat(r.a, card, q), r.p.name, where].filter(Boolean).join(' · '),
        icon: q.kind === 'pr' ? 'merge' : q.kind === 'commit' ? 'branch' : 'file',
        keywords: q.target,
        run: () =>
          here
            ? c.navigate({ t: 'openTask', id: key as never })
            : c.navigate({ t: 'openView', id: REPO_VIEW as never, params: { project: r.p.id, task: card.task } }),
      });
    }
  }
  return out;
}
