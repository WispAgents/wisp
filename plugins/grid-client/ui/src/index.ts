// wisp.grid-client's UI: Settings → Cloud (sign in to a wisp Grid, this computer on it), and the same sign-in in
// Settings → Machines.
import { createSignal, lazy } from 'solid-js';
import { entityKey, type SettingRow } from '@wisp/client';
import { defineExtension, defineView, viewIntent, type PluginUiDef } from '@wisp/shell';
import { catalogue, t } from './i18n.ts';
import { gridHome, offerReach } from './back.ts';
import { watchHomeScreen } from './homescreen.ts';
import { cloudRow } from './preview.ts';
import { asked, PHONE_ON_HOME, phoneOf, VIEW_PHONE } from './phone.ts';

// where a box's page shows loads with the first task page, never on the first screen (ADR-0011)
const [box, setBox] = createSignal<typeof import('./box-preview.ts')>();

const ui: PluginUiDef = {
  id: 'wisp.grid-client',
  settings: [{ id: 'cloud', group: 'computers', title: 'grid-client.pane', icon: 'cloud', order: 20, component: lazy(() => import('./panes/Cloud.tsx')) }],
  // this computer on a grid, in Settings → Machines too, where v1 had it (.mc-grid)
  extensions: [
    defineExtension({ id: 'grid-client.machines', attachTo: { id: 'shell.settings:machines' }, component: lazy(() => import('./panes/Reach.tsx')) }),
    // Machines → Add a computer's first way (owner's pick A, 2026-12-13): through your grid, before Over SSH
    defineExtension({ id: 'grid-client.machines.add', attachTo: { id: 'shell.machines:add' }, component: lazy(() => import('./panes/ThroughGrid.tsx')) }),
    // Machines → Add to your phone's first way (ADR-0161): sign in first, then the QR that signs the phone in
    defineExtension({ id: 'grid-client.phone', attachTo: { id: 'shell.settings:phone' }, component: lazy(() => import('./panes/PhoneGrid.tsx')) }),
    // Settings → General's Phone app row (ADR-0169): where you stand with the phone apps, Get it, and Home's switch
    defineExtension({ id: 'grid-client.phoneApp', attachTo: { id: 'shell.settings:general' }, component: lazy(() => import('./panes/PhoneRow.tsx')) }),
  ],
  // Get wisp on your phone (ADR-0169): the iPhone's and Android's early access, from Home's card or Settings
  views: [defineView({ kind: VIEW_PHONE, slot: 'overlay', overlay: 'dialog', parse: () => null, title: () => t('grid-client.phoneApp.title'), component: lazy(() => import('./panes/PhoneApp.tsx')) })],
  // a box's localhost in an answer's preview block, at the grid's preview address (ADR-0064)
  previewAddresses: [
    {
      id: 'grid-client.box',
      map: (ctx) => {
        void import('./box-preview.ts').then(setBox);
        let at: ((url: string) => string | undefined) | undefined;
        return (url) => {
          const b = box();
          return b && (at ??= b.previewAddress(ctx))(url);
        };
      },
    },
  ],
  // a cloud wisp's way back to its grid's Home (docs/ux/2026-11-18-grid.md #9), in the account menu
  accountLinks: [{ id: 'grid-client.home', label: (o) => t(o?.phone ? 'grid-client.back.cloud' : 'grid-client.back.grid'), hint: () => t('grid-client.back.gridHint'), icon: 'cloud', href: (c) => gridHome(cloudRow(c)()) }],
  // putting this computer on a grid, among Home's set-up tips: never on a grid box, which is on one already
  homeTips: [
    {
      id: 'grid-client.reach',
      icon: 'cloud',
      title: () => t('grid-client.tip.reach'),
      body: () => t('grid-client.tip.reachBody'),
      cta: () => t('grid-client.tip.setUp'),
      offered: (c) => offerReach(cloudRow(c)()),
      open: ({ settings }) => settings('cloud'),
    },
    // the phone apps (ADR-0169), while Settings → General's switch is on, until you've asked; never in the phone apps
    {
      id: 'grid-client.phoneApp',
      icon: 'phone',
      title: () => t('grid-client.tip.phone'),
      body: () => t('grid-client.tip.phoneBody'),
      cta: () => t('grid-client.tip.phoneGo'),
      offered: (c) => c.entities.row<SettingRow>('setting', entityKey(c.home, PHONE_ON_HOME))()?.value === true && !asked(phoneOf(cloudRow(c)())),
      open: ({ client }) => client.navigate(viewIntent({ kind: VIEW_PHONE, slot: 'overlay', overlay: 'dialog' }, null)),
    },
  ],
  // on a grid box, the manifest and Apple's Home Screen tags (F-phone-6, v1 homescreen.js)
  setup: watchHomeScreen,
  catalogue,
};
export default ui;
