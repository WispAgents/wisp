// wisp.machine's UI: This Mac (This PC, This computer) as a Settings pane and a page, the top-bar
// chip that opens it when it matters, the RAM column on heavy task rows, and ⌘K's "What's using
// my computer". Each component loads on first show.

import { defineExtension, definePalette, definePluginUi, defineSettingsPane, defineView } from './define.ts';
import { lazy } from 'solid-js';
import catalogue from './i18n/en.json' with { type: 'json' };
import { openSettings } from './open-settings.ts';
import { STATIC_NAME_KEY } from './names.ts';
// the chip's gate is small and here; the chip loads only when it has something to show (ChipGate.tsx)
import Chip from './ChipGate.tsx';

const Pane = lazy(() => import('./MachinePane.tsx'));

const Ram = lazy(() => import('./RamCell.tsx'));
const Page = lazy(() => import('./MachinePage.tsx'));
const Load = lazy(() => import('./LoadGroup.tsx'));
const TaskRes = lazy(() => import('./TaskRes.tsx'));

export default definePluginUi({
  id: 'wisp.machine',
  catalogue,
  settings: [defineSettingsPane({ id: 'machine', group: 'computers', title: STATIC_NAME_KEY, icon: 'laptop', component: Pane, order: 50 })],
  views: [
    defineView<{ peer?: string }>({
      kind: 'machine.this',
      slot: 'main',
      parse: (p) => (p && typeof p === 'object' && typeof (p as { peer?: unknown }).peer === 'string' ? { peer: (p as { peer: string }).peer } : {}),
      component: Page,
    }),
  ],
  extensions: [
    // folded into the bar's More, it opens the pane as the chip does (it did nothing there, owner 2026-12-04)
    defineExtension({
      id: 'machine.chip',
      attachTo: { id: 'shell.topbar:machines' },
      component: Chip,
      bar: { icon: 'laptop', label: STATIC_NAME_KEY, priority: 40, select: (p) => openSettings((i) => p.client.navigate(i), 'machine') },
      order: -1,
    }),
    // Settings → Usage → Machine load (v1 .sx-load)
    defineExtension({ id: 'machine.load', attachTo: { id: 'shell.settings:usageEnd' }, component: Load }),
    // a task's Resources, under its usage lines in the details column (before the workflows' card, -100)
    defineExtension({ id: 'machine.task', attachTo: { id: 'shell.task:details' }, order: -200, component: TaskRes }),
    defineExtension({ id: 'machine.ram', attachTo: { id: 'shell.row:head' }, component: Ram, if: (p) => (p.session?.() as { res?: unknown } | undefined)?.res !== undefined }),
  ],
  palette: [
    definePalette({
      id: 'machine.palette',
      order: 60,
      items: (ctx) => [
        {
          id: 'machine.open',
          group: 'shell.palette.group.actions',
          label: ctx.client.t('machine.palette'),
          icon: 'laptop',
          keywords: 'memory ram cpu disk this mac pc computer',
          run: () => openSettings((i) => ctx.client.navigate(i), 'machine'),
        },
      ],
    }),
  ],
});
