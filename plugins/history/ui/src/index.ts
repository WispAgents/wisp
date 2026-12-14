// @wisp-plugin/history-ui: wisp.history's UI (ADR-0033): the Repo view, reached from ⌘K and from the project chips'
// + menu (it was a Tasks · Repo tab row over the list, which put the list 24 px lower than v1's). Loads on first show.
import { lazy } from 'solid-js';
import { definePalette, definePluginUi, defineView } from '@wisp/shell';
import { catalogue, t } from './i18n.ts';
import { REPO_VIEW } from './views.ts';
import { blameTarget } from './blame-target.ts';

export default definePluginUi({
  id: 'wisp.history',
  catalogue,
  // Save to repo in a task's ⋯ menu and under its last answer: with `later`, loaded as the first screen draws
  later: () => import('./later.ts'),
  palette: [
    definePalette({
      id: 'history.palette',
      order: 60,
      items: (ctx) => [{ id: 'history.repo', group: 'shell.palette.group.actions', label: t('history.tab.repo'), icon: 'branch', keywords: 'history git commits agents committed', run: () => ctx.client.navigate({ t: 'openView', id: REPO_VIEW as never, params: {} }) }],
      // a file, a line, a PR or a commit: the tasks behind it, local or saved in the repo (loaded only for such a query)
      deep: async (q, ctx, signal) => {
        const target = blameTarget(q);
        if (!target || ctx.narrowed) return [];
        return (await import('./blame-search.ts')).blameItems(target, ctx, signal);
      },
    }),
  ],
  views: [
    defineView<{ project?: string; task?: string }>({
      kind: REPO_VIEW,
      slot: 'main',
      parse: (p) => {
        const { project, task } = (p ?? {}) as { project?: unknown; task?: unknown };
        return { ...(typeof project === 'string' && { project }), ...(typeof task === 'string' && { task }) };
      },
      title: () => t('history.repo.title'),
      component: lazy(() => import('./Repo.tsx')),
    }),
  ],
});
