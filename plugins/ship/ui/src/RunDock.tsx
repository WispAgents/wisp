// `wisp.ship.runDock` (ADR-0176): on a phone, the task's runs ride on its reply box (`shell.task:foot`) under the PR's
// line, one line for the run that needs eyes (failed, else running, else the newest); a tap opens every run's card in a
// sheet. Nothing on a desktop: the Runs card sits in the details column there.
import { Show, createSignal, type JSX } from 'solid-js';
import type { EntityKey, PluginClient } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Card, Icon, ListRow, Sheet } from '@wisp/ui';
import { t } from './i18n.ts';
import { runLabel, runLine, runsOf, runTone, worstRun } from './model/runs.ts';
import { Runs } from './RunsCard.tsx';
import { RUN_ICON, RUN_TONE } from './tones.ts';
import { useShell } from './shell.ts';
import { useNow, useSession } from './use.ts';
import './i18n/lazy.ts';

export default function RunDock(props: ExtensionProps): JSX.Element {
  const key = (): EntityKey | undefined => (props.id ?? props.session?.()?.id) as EntityKey | undefined;
  const phone = useShell().platform.phone;
  return (
    <Show when={phone && key()} keyed>
      {(k) => <Dock client={props.client} k={k} />}
    </Show>
  );
}

function Dock(props: { readonly client: PluginClient; readonly k: EntityKey }): JSX.Element {
  const s = useSession(props.client, () => props.k);
  const now = useNow(props.client, 1_000);
  const [open, setOpen] = createSignal(false);
  const shown = () => {
    const runs = runsOf(s());
    return worstRun(runs) ?? [...runs].sort((a, b) => b.attachedAt - a.attachedAt)[0];
  };
  const more = (): number => runsOf(s()).length - 1;
  return (
    <Show when={shown()}>
      {(r) => (
        <>
          <Card part="ship.runDock" tone={RUN_TONE[runTone(r())]} pad="2">
            <ListRow
              part="ship.runDock.row"
              title={more() > 0 ? t('wisp.ship.runs.dockMore', { run: runLabel(r()), count: more() }) : runLabel(r())}
              sub={runLine(t, r(), now())}
              lead={<Icon name={RUN_ICON[runTone(r())]} size="md" tone={RUN_TONE[runTone(r())]} />}
              onOpen={() => setOpen(true)}
            />
          </Card>
          <Sheet title={t('wisp.ship.runs.title')} open={open()} onOpenChange={setOpen} part="ship.runDock.sheet">
            <Runs client={props.client} k={props.k} />
          </Sheet>
        </>
      )}
    </Show>
  );
}
