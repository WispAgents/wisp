// What the first screen never draws (ADR-0067, ADR-0105): the Design button in a task's head, the agent's ask and the
// notes over the reply box, the Settings row, Edit in Design mode under an app's card; the reply box's prompt source
// (the notes go at the top of the next message, their screenshots as its files); ⇧D and ⌘K's Design mode.
import { lazy } from 'solid-js';
import { defineExtension } from '@wisp/shell';
import type { PluginUiLater } from '@wisp/shell/contract';
import { untracked } from '@wisp/client';
import { openDesign } from './open.ts';
import { pinsOf } from './pins.ts';
import { pendingNotes } from './send.ts';
import { designOn } from './setting.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

/** The views' code (index.ts names them; their imports are written here, see there). */
export const Stage = lazy(() => import('./Stage.tsx'));
export const EditStuff = lazy(() => import('./EditStuff.tsx'));

const taskOf = (focused: string | undefined, nav: { main: { kind: string; id?: unknown } }): string | undefined => focused ?? (nav.main.kind === 'task' ? String(nav.main.id) : undefined);

const later: PluginUiLater = {
  extensions: [
    defineExtension({ id: 'design.head', attachTo: { id: 'shell.task:head' }, component: lazy(() => import('./HeadButton.tsx')) }),
    defineExtension({ id: 'design.foot', attachTo: { id: 'shell.task:foot' }, component: lazy(() => import('./Foot.tsx')) }),
    defineExtension({ id: 'design.setting', attachTo: { id: 'shell.settings:tasks' }, component: lazy(() => import('./SettingRow.tsx')) }),
    // under it, Devices (a live simulator, emulator or phone in the stage)
    defineExtension({ id: 'design.devices.setting', attachTo: { id: 'shell.settings:tasks' }, component: lazy(() => import('./DevicesSettingRow.tsx')) }),
    // under an app's card in an answer: Edit in Design mode
    defineExtension({ id: 'design.stuff', attachTo: { id: 'shell.block:stuff' }, component: lazy(() => import('./StuffAct.tsx')) }),
  ],
  prompt: [
    {
      id: 'design.notes',
      trigger: '/',
      where: ['reply'],
      order: 98,
      items: () => [],
      // switched off, the drafts stay where they are, hidden, and go with nothing (the tray is gone too)
      waiting: (ctx) => (untracked(designOn(ctx.client)) ? pinsOf(ctx.client).of(ctx.task).filter((p) => p.state === 'draft').length : 0),
      pending: (text, ctx) => (untracked(designOn(ctx.client)) ? pendingNotes(text, ctx.client, ctx.task) : undefined),
    },
  ],
  palette: [
    {
      id: 'design.toggle',
      order: 25,
      items: (ctx) => {
        const task = taskOf(ctx.focused, ctx.nav);
        if (!task || ctx.narrowed || !untracked(designOn(ctx.client))) return [];
        return [{ id: 'design.toggle', group: 'design.palette.group', label: 'design.toggle', icon: 'design', kbd: '⇧D', keywords: t('design.palette.keywords'), run: () => openDesign(ctx.client, ctx.nav, task) }];
      },
    },
  ],
  shortcuts: [
    {
      id: 'design.toggle',
      keys: 'shift+d',
      label: 'design.toggle',
      group: 'task',
      when: 'task',
      run: (ctx) => {
        const task = taskOf(ctx.focused, ctx.nav);
        if (!task || !untracked(designOn(ctx.client))) return false;
        openDesign(ctx.client, ctx.nav, task);
        return true;
      },
    },
  ],
};
export default later;
