// wisp.browser's UI (ADR-0191, wisp for Chrome): Settings → Chrome (the switch, how to add it, the browsers paired),
// and the card a browser's request shows at the top of the task list until you Allow or Deny it.
import { lazy } from 'solid-js';
import { defineExtension, type PluginUiDef } from '@wisp/shell';
import { anyAsking } from './gate.ts';
import { catalogue } from './i18n/catalogue.ts';

const ui: PluginUiDef = {
  id: 'wisp.browser',
  catalogue,
  settings: [{ id: 'chrome', group: 'computers', title: 'browser.pane', icon: 'web', order: 60, component: lazy(() => import('./panes/Chrome.tsx')) }],
  extensions: [
    defineExtension({ id: 'browser.ask', attachTo: { id: 'shell.list:top' }, if: (p) => anyAsking(p.client), component: lazy(() => import('./Ask.tsx')) }),
  ],
};
export default ui;
