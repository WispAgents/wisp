// @wisp-plugin/sandbox-ui: wisp.sandbox's UI (ADR-0047). `/sandbox …` in New task opens a placeholder for the task at
// once (the Sandbox pill from the first frame) and a row on top of the task list while its sandbox comes up (a glowing
// grid; Claude's sign-in right there when it's missing), then the task itself; Sandbox in New task's
// Run on does the same with what's typed (TRY-19), offered while this wisp's grid makes sandboxes or the user has a
// destination of their own (ADR-0192: Run on lists them, the pill names where it goes, pick.ts); Settings →
// Computers → Sandboxes: the Claude sign-in for every sandbox, env vars, the destinations, and each sandbox with its owner.
import { lazy } from 'solid-js';
import { uuidv7, type EntityKey, type Json, type PeerId, type PluginClient } from '@wisp/client';
import { defineExtension, defineView, definePluginUi } from '@wisp/shell';
import { catalogue, t } from './i18n.ts';
import { reopenOf, sandboxPrompt, type KeptRow } from './model.ts';
import { anyLaunch } from './launches.ts';
import { choices, choose, destinationFor, offered, pillLabel } from './pick.ts';
import { LAUNCHING, parseLaunching } from './views.ts';

/** `/sandbox …`: its launch row at once (the list and its page, optimistic), its page now, the sandbox behind them. */
const open = (c: PluginClient, prompt: string, launch: unknown): void => {
  const id = uuidv7();
  // Run on's pick (ADR-0192): where it goes, unless the prompt names its own (`@aws-work …`)
  const destination = destinationFor(prompt);
  c.navigate({ t: 'openView', id: LAUNCHING as never, params: { id, prompt } as Json });
  void import('./commands.ts').then(({ start }) =>
    c.run(start, {
      peer: c.home as PeerId,
      id,
      at: Date.now(),
      args: { prompt, ...((launch ?? {}) as Record<string, unknown>), ...(destination !== undefined && { destination }) },
    }),
  );
};

export default definePluginUi({
  id: 'wisp.sandbox',
  catalogue,
  settings: [{ id: 'sandboxes', group: 'computers', title: 'sandbox.pane', icon: 'box', order: 25, component: lazy(() => import('./Sandboxes.tsx')) }],
  // the launches on top of the task list, only while there is one
  extensions: [defineExtension({ id: 'sandbox.launches', attachTo: { id: 'shell.list:top' }, if: (p) => anyLaunch(p.client), component: lazy(() => import('./LaunchRows.tsx')) })],
  views: [defineView({ kind: LAUNCHING, slot: 'main', parse: parseLaunching, title: () => t('sandbox.pill'), component: lazy(() => import('./Launching.tsx')) })],
  prompt: [
    {
      id: 'sandbox.slash',
      trigger: '/',
      where: ['home'],
      order: 95,
      items: () => [],
      send: (text, ctx) => {
        const prompt = sandboxPrompt(text);
        if (prompt === null || !prompt) return false;
        open(ctx.client, prompt, ctx.launch);
        return true;
      },
    },
    // a reply on a task kept from its deleted sandbox (ADR-0203): it reopens in a new one, the reply its follow-up there
    {
      id: 'sandbox.reopen',
      trigger: '/',
      where: ['reply'],
      order: 5,
      items: () => [],
      send: (text, ctx) => {
        const r = reopenOf(ctx.client.home, ctx.task, ctx.client.entities.row<KeptRow>('session', ctx.task as EntityKey)(), text);
        if (!r) return false;
        open(ctx.client, text, r);
        return true;
      },
    },
  ],
  launchTargets: [
    {
      id: 'sandbox.box',
      label: pillLabel,
      icon: 'box',
      order: 10,
      offered,
      launch: (prompt, ctx) => open(ctx.client, prompt, ctx.launch),
      warm: (prompt, ctx) => void import('./warm-up.ts').then((m) => m.warmUp(ctx.client, prompt, ctx.launch)),
      choices,
      choicesTitle: () => t('sandbox.pick.title'),
      choose,
    },
  ],
});
