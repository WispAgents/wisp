// wisp.secrets' UI (ADR-0181, mock B): Settings → Secrets (the switch, 1Password, every secret by name), the request
// band over an open task, and the dialog that answers one. Each part loads with import() on first show.

import { lazy } from 'solid-js';
import { ALL } from './commands.ts';
import { defineExtension, definePluginUi, defineView } from './define.ts';
import { catalogue, t } from './i18n.ts';
import { VIEW, answerParams } from './views.ts';

export default definePluginUi({
  id: 'wisp.secrets',
  settings: [{ id: 'secrets', group: 'agents', title: 'secrets.pane', icon: 'lock', order: 16, component: lazy(() => import('./panes/Secrets.tsx')) }],
  extensions: [defineExtension({ id: 'wisp.secrets.band', attachTo: { id: 'shell.task:band' }, component: lazy(() => import('./Band.tsx')) })],
  views: [
    defineView({
      kind: VIEW.answer,
      slot: 'overlay',
      overlay: 'dialog',
      size: 'md',
      parse: answerParams,
      component: lazy(() => import('./Answer.tsx')) as never,
      title: (p) => t('secrets.answer.title', { name: p.name }),
    }),
  ],
  commands: ALL,
  catalogue,
});
