// A task row's run chip (ADR-0176): `● Release · run #4821` while a run it follows is running or failed, in its tone, how far
// it got in the tooltip. On a short row it ends in an ellipsis (the PR's chip stays whole); the tooltip leads with its name. A passed or cancelled run leaves the row (the card still has it).
import { Show, type JSX } from 'solid-js';
import type { EntityKey } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { ToneChip } from '@wisp/ui';
import { t } from './i18n.ts';
import { runLabel, runLine, runsOf, runTone, worstRun } from './model/runs.ts';
import { RUN_TONE } from './tones.ts';
import { useNow, useSession } from './use.ts';
import './i18n/lazy.ts';

export default function RunPill(props: ExtensionProps): JSX.Element {
  const key = (): EntityKey | undefined => (props.id ?? props.session?.()?.id) as EntityKey | undefined;
  const s = useSession(props.client, key);
  const now = useNow(props.client, 30_000);
  return (
    <Show when={worstRun(runsOf(s()))}>
      {(r) => <ToneChip part="card.run" label={runLabel(r())} shrink tone={RUN_TONE[runTone(r())]} live={runTone(r()) === 'pending'} title={`${runLabel(r())} · ${runLine(t, r(), now())}`} />}
    </Show>
  );
}
