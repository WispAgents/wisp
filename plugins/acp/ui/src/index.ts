// wisp.acp's UI (ADR-0158): in Settings → Agents, the Add an agent item (the switch, ACP's registry and an agent by its
// command line) and, in an added agent's own detail, its Test, command, env and Remove.
import { lazy } from 'solid-js';
import { defineExtension, type PluginUiDef } from '@wisp/shell';
import { catalogue } from './i18n.ts';

const ui: PluginUiDef = {
  id: 'wisp.acp',
  extensions: [
    // an item of its own at the end of Settings → Agents' list; `bar.label` is the item's words
    defineExtension({ id: 'acp.add', attachTo: { id: 'shell.settings:agentsAdd' }, component: lazy(() => import('./panes/AddAgent.tsx')), bar: { icon: 'plus', label: 'acp.add.item', priority: 0 } }),
    // an added agent's own rows, under what Settings → Agents shows for every harness
    defineExtension({ id: 'acp.agent', attachTo: { id: 'shell.settings:harness' }, component: lazy(() => import('./panes/AgentSetup.tsx')) }),
    // a signed-out ACP agent's sign-in in the harness picker and on Home (ADR-0164); nothing for other harnesses
    defineExtension({ id: 'acp.runner-signin', attachTo: { id: 'shell.runner:signin' }, component: lazy(() => import('./panes/SignIn.tsx')) }),
  ],
  catalogue,
};
export default ui;
