// wisp.stuff's UI, the part only a press reaches (ADR-0067: PluginUiDef.later): loaded as the first screen draws.
import { lazy } from 'solid-js';
import { entityKey } from '@wisp/client';
import { defineExtension, type PluginUiLater } from '@wisp/shell';
import { taskTabs } from './panes/grant.ts';
import { PANES_KEY } from './pins.tsx';
import { ITEM, type Item } from './types.ts';
import { shareable, type ShareRow } from './share/params.ts';
import { GUEST_VIEW, liveLink, slotOf, switchKey, waiting } from './guest/model.ts';
import './i18n/lazy.ts';

const later: PluginUiLater = {
  // apps pinned beside tasks (v1 panel.js "pane:<id>"): a tab each in the panel beside the open task
  sideTabs: [
    {
      id: 'wisp.stuff.panes',
      tabs: ({ client: c }) => taskTabs(c.entities.row<{ value?: unknown }>('setting', entityKey(c.home, PANES_KEY))()?.value, c.entities.list<Item>(ITEM)() as readonly Item[], (k, v) => c.t(k, v)),
      component: lazy(() => import('./TaskPane.tsx')),
    },
  ],
  extensions: [
    // live guest links (ADR-0181, the owner's pick B): Guest · live in the task's head while its link works, the
    // guest's Requests over the reply box while one waits, and the switch in Settings → General; here, not on the
    // first screen (its JS budget, ADR-0011): they come as it draws
    defineExtension({ id: 'wisp.stuff.guestHead', attachTo: { id: 'shell.task:head' }, order: 10, if: (p) => !!liveLink(slotOf(p.session?.()), Date.now()), component: lazy(() => import('./guest/GuestHead.tsx')) }),
    defineExtension({ id: 'wisp.stuff.guestDock', attachTo: { id: 'shell.task:foot' }, order: 5, if: (p) => waiting(slotOf(p.session?.())).length > 0, component: lazy(() => import('./guest/GuestDock.tsx')) }),
    defineExtension({ id: 'wisp.stuff.guestSwitch', attachTo: { id: 'shell.settings:tasks' }, order: 60, component: lazy(() => import('./guest/GuestSwitch.tsx')) }),
    // Share… in a task's row menu (v1 taskMenu: shareable, a task of yours on this computer)
    defineExtension({
      id: 'wisp.stuff.rowShare',
      attachTo: { id: 'shell.row:menu' },
      component: () => null,
      order: 40,
      if: (p) => shareable(p.session?.() as ShareRow | undefined),
      bar: {
        icon: 'share',
        label: 'stuff.share.menu',
        priority: 40,
        section: 'task',
        select: (p) => p.client.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'stuff.share' as never, params: { session: String((p.session?.() as ShareRow | undefined)?.id ?? '') } } }),
      },
    }),
    // Share with guest… under Share… (ADR-0181, the owner's pick B): with Live guest links on
    defineExtension({
      id: 'wisp.stuff.rowGuest',
      attachTo: { id: 'shell.row:menu' },
      component: () => null,
      order: 41,
      if: (p) => shareable(p.session?.() as ShareRow | undefined) && p.client.entities.row<{ value?: unknown }>('setting', switchKey(p.client.home, (p.session?.() as ShareRow | undefined)?.id))()?.value === true,
      bar: {
        icon: 'web',
        label: 'stuff.guest.menu',
        priority: 41,
        section: 'task',
        select: (p) => p.client.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: GUEST_VIEW as never, params: { session: String((p.session?.() as ShareRow | undefined)?.id ?? '') } } }),
      },
    }),
  ],
};
export default later;
