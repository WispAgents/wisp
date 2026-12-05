// A run's link in the open task's turns (ADR-0174, as ADR-0145 does for PRs): its live chip in the run's tone, a card
// on hover (title, state, jobs), a click opens it on GitHub. Only for the task's own runs.
import { Show, type JSX } from 'solid-js';
import type { EntityKey } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { PrPeek } from '@wisp/ui';
import { t } from './i18n.ts';
import { jobState, runLabel, runLine, runOfLink, runTone } from './model/runs.ts';
import { RUN_TONE } from './tones.ts';
import { useShell } from './shell.ts';
import { useNow, useSession } from './use.ts';
import './i18n/lazy.ts';

export default function RunLink(props: ExtensionProps): JSX.Element {
  const key = (): EntityKey | undefined => (props.id ?? props.session?.()?.id) as EntityKey | undefined;
  const k = key(); // a task's turns never change task under them
  const s = useSession(props.client, () => k);
  const shell = useShell();
  const now = useNow(props.client, 30_000);
  const found = () => runOfLink(s(), props.href);
  const checks = () => {
    const jobs = found()?.jobs ?? [];
    const n = (st: string): number => jobs.filter((j) => jobState(j) === st).length;
    return { pass: n('pass'), fail: n('fail'), pending: n('pending') };
  };
  return (
    <Show when={found()}>
      {(r) => (
        <PrPeek
          part="run.link"
          label={runLabel(r())}
          tone={RUN_TONE[runTone(r())]}
          live={runTone(r()) === 'pending'}
          title={r().title || runLabel(r())}
          line={runLine(t, r(), now())}
          {...(r().branch && { head: r().branch })}
          checks={checks()}
          hint={t('wisp.ship.runs.linkHint')}
          onOpen={() => shell.platform.openExternal(r().url)}
        />
      )}
    </Show>
  );
}
