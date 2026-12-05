// The Runs card (ADR-0174, owner's pick B, 2026-12-05): under the PR card in the open task's details column, a card per
// GitHub Actions run the task follows. Its row (workflow #n, branch · commit · state, GitHub), its jobs with how long
// each took, the Wake switch, and Re-run failed / Cancel / stop following. A run that passed folds to its row. On a
// phone the dock (RunDock) opens the same cards in a sheet.
import { For, Show, createSignal, type JSX } from 'solid-js';
import { CommandError, type EntityKey, type PluginClient } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Button, Card, CheckList, CheckRow, FoldRow, Icon, IconButton, Inline, ListRow, Stack, Switch, Text } from '@wisp/ui';
import { runCancel, runDetach, runRerun, runWake } from './commands.ts';
import { t } from './i18n.ts';
import { isDone, jobState, jobsInOrder, jobTime, runLabel, runRef, runsOf, runSub, runTone, type RunTone } from './model/runs.ts';
import { useShell } from './shell.ts';
import { RUN_ICON, RUN_TONE } from './tones.ts';
import type { AttachedRun } from './types.ts';
import { useNow, useSession } from './use.ts';
import './i18n/lazy.ts';

/** The shell toasts a refusal: the caller only stops waiting. */
const quiet = (p: Promise<unknown>): void =>
  void p.catch((err: unknown) => {
    if (!(err instanceof CommandError)) throw err;
  });


export default function RunsCard(props: ExtensionProps): JSX.Element {
  const key = (): EntityKey | undefined => (props.id ?? props.session?.()?.id) as EntityKey | undefined;
  // a phone draws the runs on its reply box instead (RunDock)
  const phone = useShell().platform.phone;
  return (
    <Show when={!phone && key()} keyed>
      {(k) => <Runs client={props.client} k={k} />}
    </Show>
  );
}

/** Every run of the task, newest attached first. */
export function Runs(props: { readonly client: PluginClient; readonly k: EntityKey }): JSX.Element {
  const s = useSession(props.client, () => props.k);
  const runs = (): readonly AttachedRun[] => [...runsOf(s())].sort((a, b) => b.attachedAt - a.attachedAt);
  return (
    <Show when={runs().length > 0}>
      <Stack gap="2" part="ship.runs">
        <For each={runs()}>{(r) => <RunCard client={props.client} k={props.k} run={r} />}</For>
      </Stack>
    </Show>
  );
}

function RunCard(props: { readonly client: PluginClient; readonly k: EntityKey; readonly run: AttachedRun }): JSX.Element {
  const shell = useShell();
  const now = useNow(props.client, 1_000);
  const tone = (): RunTone => runTone(props.run);
  // a run that passed folds to its row; a click unfolds it
  const [open, setOpen] = createSignal<boolean | undefined>(undefined);
  const unfolded = (): boolean => open() ?? tone() !== 'pass';
  const args = (): { key: EntityKey; run: string } => ({ key: props.k, run: runRef(props.run) });
  // passed and skipped jobs fold into one line (the PR pane's way): what's left to watch stays in sight
  const [jobsOpen, setJobsOpen] = createSignal(false);
  const settled = (): number => props.run.jobs.filter((j) => ['pass', 'skipped'].includes(jobState(j))).length;
  const jobs = () => jobsInOrder(props.run).filter((j) => jobsOpen() || settled() < 2 || !['pass', 'skipped'].includes(jobState(j)));
  const [busy, setBusy] = createSignal('');
  const act = (what: string, p: Promise<unknown>): void => {
    setBusy(what);
    quiet(p.finally(() => setBusy('')));
  };
  return (
    <Card part="ship.run" tone={RUN_TONE[tone()]} pad="2">
      <Stack gap="2">
        <ListRow
          part="ship.run.row"
          title={runLabel(props.run)}
          sub={runSub(t, props.run, now())}
          lead={<Icon name={RUN_ICON[tone()]} size="md" tone={RUN_TONE[tone()]} />}
          actions={<IconButton icon="external" size="xs" part="ship.run.github" label={t('wisp.ship.runs.github')} onClick={() => shell.platform.openExternal(props.run.url)} />}
          onOpen={() => setOpen(!unfolded())}
        />
        <Show when={unfolded()}>
          <Show when={props.run.jobs.length > 0}>
            <CheckList label={t('wisp.ship.runs.jobs')} part="ship.run.jobs">
              <For each={jobs()}>
                {(j) => (
                  <CheckRow
                    part="ship.run.job"
                    // the step that failed rides on the name: the card is too narrow for the kit's note column
                    name={j.failedStep ? `${j.name} · ${j.failedStep}` : j.name}
                    state={jobState(j)}
                    duration={jobTime(t, j, now())}
                    {...(j.url && {
                      actions: <IconButton icon="external" size="xs" label={t('wisp.ship.runs.log', { name: j.name })} onClick={() => shell.platform.openExternal(j.url)} />,
                    })}
                  />
                )}
              </For>
            </CheckList>
            <Show when={settled() >= 2}>
              <FoldRow
                part="ship.run.fold"
                icon="check"
                tone="good"
                expanded={jobsOpen()}
                onClick={() => setJobsOpen(!jobsOpen())}
                label={jobsOpen() ? t('wisp.ship.runs.foldPassed') : t('wisp.ship.runs.passedJobs', { count: settled() })}
              />
            </Show>
          </Show>
          <Show when={!isDone(props.run)}>
            <Inline gap="2" justify="between" part="ship.run.wake">
              <Text size="sm" tone="muted">
                {t('wisp.ship.runs.wake')}
              </Text>
              <Switch
                part="ship.run.wakeSwitch"
                aria-label={t('wisp.ship.runs.wake')}
                checked={props.run.wake}
                onChange={(on) => quiet(props.client.run(runWake, { ...args(), wake: on }))}
              />
            </Inline>
          </Show>
          <Inline gap="1" justify="between" part="ship.run.bar">
            <Inline gap="1">
              <Show when={tone() === 'fail'}>
                <Button size="xs" variant="ghost" icon="replay" part="ship.run.rerun" loading={busy() === 'rerun'} onClick={() => act('rerun', props.client.run(runRerun, { ...args(), failed: true }))}>
                  {t('wisp.ship.runs.rerunFailed')}
                </Button>
              </Show>
              <Show when={isDone(props.run) && tone() !== 'fail'}>
                <Button size="xs" variant="ghost" icon="replay" part="ship.run.rerunAll" loading={busy() === 'rerun'} onClick={() => act('rerun', props.client.run(runRerun, { ...args(), failed: false }))}>
                  {t('wisp.ship.runs.rerun')}
                </Button>
              </Show>
              <Show when={!isDone(props.run)}>
                <Button size="xs" variant="ghost" icon="stop" part="ship.run.cancel" loading={busy() === 'cancel'} onClick={() => act('cancel', props.client.run(runCancel, args()))}>
                  {t('wisp.ship.runs.cancel')}
                </Button>
              </Show>
            </Inline>
            <IconButton icon="x" size="xs" part="ship.run.detach" label={t('wisp.ship.runs.detach')} onClick={() => quiet(props.client.run(runDetach, args()))} />
          </Inline>
        </Show>
      </Stack>
    </Card>
  );
}
