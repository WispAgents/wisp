// @wisp-plugin/ship-ui: wisp.ship's UI (v1 ship.js). A task row's PR pill, the PR card in the open task's
// details column, and Ship it's dialog (an overlay view). Each component loads on first show.
import { lazy } from 'solid-js';
import { defineExtension, definePluginUi, defineView } from '@wisp/shell';
import { catalogue } from './i18n.ts';
import { parseShipParams } from './params.ts';
import { SHIP_VIEW } from './view-id.ts';
import { prOf } from './model/prs.ts';
import { prOfLink } from './model/link.ts';
import { runOfLink, runsOf, worstRun } from './model/run-match.ts';
import { dialogTitle } from './model/title.ts';
import { t } from './i18n.ts';
import type { ShipSession } from './types.ts';
import { shipRow } from './row.ts';
import type { ExtensionProps } from '@wisp/shell/contract';

/** The row an extension is shown for, flat and keyed by its entity key (`p.id` in task inputs). */
const sess = (p: ExtensionProps): ShipSession | undefined => shipRow(p.session?.(), p.id);

export default definePluginUi({
  id: 'wisp.ship',
  catalogue: catalogue as Record<string, string>,
  // Ship it…, Merge PR and Review PR in a task's row menu: loaded as the first screen draws (ADR-0067)
  later: () => import('./later.ts'),
  extensions: [
    // `● #412` on a task's row, in the PR's tone
    // only on a row with a PR or a ship in flight: the rest get no pill's box at all (v1)
    defineExtension({
      id: 'wisp.ship.pill',
      attachTo: { id: 'shell.row:head' },
      component: lazy(() => import('./PrPill.tsx')),
      if: (p) => {
        const s = sess(p);
        return !!s?.shipping || prOf(s) !== undefined;
      },
    }),
    // `● Release · run #4821` on a task's row while a run it follows runs or failed (ADR-0176)
    defineExtension({
      id: 'wisp.ship.runPill',
      attachTo: { id: 'shell.row:head' },
      component: lazy(() => import('./RunPill.tsx')),
      if: (p) => worstRun(runsOf(sess(p))) !== undefined,
    }),
    // the PR card in the open task's details column (over the turns on a phone), in sight while they scroll: its line
    // and what to do next (Merge, Fix conflicts)
    // a PR's link in the open task's turns (a pasted prompt, the agent's answer) as its live chip, card on hover
    // (ADR-0145); only for the task's own PRs, so the `if` is the light matcher and the chip loads on first show
    defineExtension({
      id: 'wisp.ship.link',
      attachTo: { id: 'shell.task:link' },
      component: lazy(() => import('./PrLink.tsx')),
      if: (p) => prOfLink(sess(p), p.href) !== undefined,
    }),
    // a run's link in the turns as its live chip (ADR-0176)
    defineExtension({
      id: 'wisp.ship.runLink',
      attachTo: { id: 'shell.task:link' },
      component: lazy(() => import('./RunLink.tsx')),
      if: (p) => runOfLink(sess(p), p.href) !== undefined,
    }),
    // Settings → General → tasks: Follow PRs I link (`ship.attachPasted`, ADR-0145)
    defineExtension({ id: 'wisp.ship.attachPasted', attachTo: { id: 'shell.settings:tasks' }, component: lazy(() => import('./PastedRow.tsx')) }),
    defineExtension({ id: 'wisp.ship.strip', attachTo: { id: 'shell.task:details' }, component: lazy(() => import('./PrStrip.tsx')) }),
    // a phone's PR line on the reply box (PrDock); the strip above draws nothing there
    defineExtension({ id: 'wisp.ship.dock', attachTo: { id: 'shell.task:foot' }, component: lazy(() => import('./PrDock.tsx')) }),
    // the Runs card under the PR card (ADR-0176, pick B), and its line on a phone's reply box; only on a task with runs
    defineExtension({ id: 'wisp.ship.runs', attachTo: { id: 'shell.task:details' }, component: lazy(() => import('./RunsCard.tsx')), if: (p) => runsOf(sess(p)).length > 0 }),
    defineExtension({ id: 'wisp.ship.runDock', attachTo: { id: 'shell.task:foot' }, component: lazy(() => import('./RunDock.tsx')), if: (p) => runsOf(sess(p)).length > 0 }),
    // Settings → General → tasks: Follow GitHub Actions runs (`ship.runs`, off by default)
    defineExtension({ id: 'wisp.ship.runsSetting', attachTo: { id: 'shell.settings:tasks' }, component: lazy(() => import('./RunsRow.tsx')) }),
  ],
  // its title from the click's guess ("Ship it", "Push to PR #412"), never the shell's fallback
  views: [defineView({ kind: SHIP_VIEW, slot: 'overlay', overlay: 'dialog', parse: parseShipParams, title: (p) => dialogTitle(t, p.guess), component: lazy(() => import('./ShipDialog.tsx')) })],
});
