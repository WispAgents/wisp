// `wisp.ship.runDock` (ADR-0176): on a phone, the task's runs ride on its reply box (`shell.task:foot`). With a PR they
// are chips on the PR's own line (PrStrip's dock, pick B 2026-12-12), so this draws only while that line doesn't: no PR
// yet, or a ship's stages show in its place. The same chips, and a tap opens every run's card in a sheet. On a desktop
// the same line (`ship.runDock.narrow`) shows only while the pane is narrow (ship.css): the details are then a row in
// the sticky bar over the turns, and a few run cards stacked there hid the whole chat; the wide pane's column keeps
// the cards (RunsCard) and the line hides.
import { Show, createMemo, createSignal, type JSX } from 'solid-js';
import type { EntityKey, PluginClient } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { DockChips, Sheet } from '@wisp/ui';
import { t } from './i18n.ts';
import { dockLine } from './model/dock.ts';
import { prsOf } from './model/prs.ts';
import { Runs } from './RunsCard.tsx';
import { useShell } from './shell.ts';
import { useSession } from './use.ts';
import './i18n/lazy.ts';

export default function RunDock(props: ExtensionProps): JSX.Element {
  const key = (): EntityKey | undefined => (props.id ?? props.session?.()?.id) as EntityKey | undefined;
  const phone = useShell().platform.phone;
  return (
    <Show when={key()} keyed>
      {(k) => <Dock client={props.client} k={k} phone={phone} />}
    </Show>
  );
}

function Dock(props: { readonly client: PluginClient; readonly k: EntityKey; readonly phone: boolean }): JSX.Element {
  const s = useSession(props.client, () => props.k);
  const [open, setOpen] = createSignal(false);
  // a phone's PR line carries the runs whenever it shows; a desktop's PR card stays in the details, so the runs keep theirs
  const own = (): boolean => !props.phone || prsOf(s()).length === 0 || !!s()?.shipping;
  const line = createMemo(() => {
    const cur = s();
    return dockLine(t, cur && { ...cur, pr: null, also: [], prs: [] });
  });
  return (
    <Show when={own() && line().runs > 0}>
      <DockChips part={props.phone ? 'ship.runDock' : 'ship.runDock.narrow'} label={line().label} chips={line().shown} more={line().more} onOpen={() => setOpen(true)} />
      <Sheet title={t('wisp.ship.runs.title')} open={open()} onOpenChange={setOpen} part="ship.runDock.sheet">
        <Runs client={props.client} k={props.k} />
      </Sheet>
    </Show>
  );
}
