// wisp.secrets' UI (ADR-0190, mock B): Settings → Secrets (the switch, 1Password, every secret by name), the requests on
// an open task (waiting ones in its reply box), and the dialog that answers one. Each part loads with import() on first show.

import { lazy } from 'solid-js';
import { ALL } from './commands.ts';
import { defineExtension, definePluginUi, defineView } from './define.ts';
import { catalogue, t } from './i18n.ts';
import { VIEW, addParams, answerParams } from './views.ts';

export default definePluginUi({
  id: 'wisp.secrets',
  settings: [{ id: 'secrets', group: 'agents', title: 'secrets.pane', icon: 'lock', order: 16, component: lazy(() => import('./panes/Secrets.tsx')) }],
  extensions: [
    defineExtension({ id: 'wisp.secrets.band', attachTo: { id: 'shell.task:band' }, component: lazy(() => import('./Band.tsx')) }),
    // waiting requests in the reply box, first (before the queued follow-ups): what the task waits on stays in view
    defineExtension({ id: 'wisp.secrets.waiting', attachTo: { id: 'shell.task:composer-top' }, order: 5, component: lazy(() => import('./Band.tsx').then((m) => ({ default: m.Waiting }))) }),
  ],
  views: [
    defineView({
      kind: VIEW.answer,
      slot: 'overlay',
      overlay: 'dialog',
      // the dialog draws its own head (the NAME and Type it | 1Password on one line, mock B)
      bare: true,
      size: 'md',
      parse: answerParams,
      component: lazy(() => import('./Answer.tsx')) as never,
      title: (p) => t('secrets.answer.title', { name: p.name }),
    }),
    // Settings → Secrets' Add secret: the same dialog, a Name field first
    defineView({
      kind: VIEW.add,
      slot: 'overlay',
      overlay: 'dialog',
      bare: true,
      size: 'md',
      parse: addParams,
      component: lazy(() => import('./Answer.tsx')) as never,
      title: () => t('secrets.add.title'),
    }),
  ],
  commands: ALL,
  catalogue,
});
