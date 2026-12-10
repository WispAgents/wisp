// The workflow board's Debug panel (ADR-0204; the owner picked mock B, design/mockups/workflow-debug.html): beside the
// board on a wide screen, a sheet on a phone. Three tabs over the run's trace: Why (what happened, the likely cause,
// each step's line), Timeline (each step's wait then work on one axis, the critical path in the accent) and Step (one
// step inspected: why it ran or didn't, what it read, who read it, the prompt it was sent; Rerun from here). Ask an agent
// is "Debug this run": a task in the run's folder told to read the same trace with wisp's tools and propose a fix.
// The reads are the CLI's and the agent's (`workflows.why|inspect|timeline`), read again as the run moves.

import { For, Show, createMemo, createResource, createSignal, type JSX } from 'solid-js';
import type { EntityKey, PluginClient } from '@wisp/client';
import { Box, Button, Callout, Inline, Pill, Select, Skeleton, Stack, Text, TimeBars, Wrap } from '@wisp/ui';
import { t } from './i18n.ts';
import {
  askAgent,
  bars,
  cents,
  debugPrompt,
  inspectRead,
  readLine,
  rerunFrom,
  short,
  slowLine,
  timelineRead,
  toneOf,
  whyRead,
  type Inspected,
  type Why,
} from './debug.ts';
import { openTask } from './use.ts';
import type { RunView, SessionRow } from './types.ts';
import './i18n/lazy.ts';

type Tab = 'why' | 'timeline' | 'step';
const TABS: readonly Tab[] = ['why', 'timeline', 'step'];

export interface DebugProps {
  readonly client: PluginClient;
  readonly session: EntityKey;
  readonly run: RunView;
  readonly row: SessionRow | undefined;
  readonly now: number;
  /** the step to open on (a card's Inspect) */
  readonly step?: string | undefined;
}

export default function Debug(props: DebugProps): JSX.Element {
  const [tab, setTab] = createSignal<Tab>(props.step ? 'step' : 'why');
  const [picked, setPicked] = createSignal<string | undefined>(props.step);
  // read again whenever the run moves (a step starts, ends, is skipped)
  const moved = createMemo(() => `${props.run.id}|${props.run.state}|${props.run.steps.map((s) => s.state).join(',')}`);
  const c = props.client;
  const k = props.session;
  const [why] = createResource(moved, () => c.run(whyRead, { session: k, run: props.run.id }).catch(() => undefined));
  const [timeline] = createResource(
    () => (tab() === 'timeline' ? moved() : undefined),
    () => c.run(timelineRead, { session: k, run: props.run.id }).catch(() => undefined),
  );
  const node = (): string => picked() ?? why()?.steps?.find((s) => s.state === 'failed' || s.state === 'skipped')?.node ?? props.run.steps[0]?.id ?? '';
  const [inspected] = createResource(
    () => (tab() === 'step' && node() ? `${moved()}|${node()}` : undefined),
    () =>
      c
        .run(inspectRead, { session: k, run: props.run.id, step: node() })
        .then((r) => r.steps[0])
        .catch(() => undefined),
  );
  const inspect = (id: string): void => {
    setPicked(id);
    setTab('step');
  };
  const [asking, setAsking] = createSignal(false);
  const ask = (step?: string): void => {
    const summary = props.row?.summary ?? {};
    const cwd = typeof summary['cwd'] === 'string' ? summary['cwd'] : undefined;
    const a = (props.row as { readonly agent?: unknown } | undefined)?.agent;
    const agent = typeof a === 'string' && a ? a : undefined;
    setAsking(true);
    void c
      .run(askAgent, {
        session: k,
        prompt: debugPrompt(props.run.id, props.run.workflow, step),
        title: t('wisp.workflows.debug.askTitle', { name: props.run.workflow }),
        ...(cwd ? { cwd } : {}),
        ...(agent ? { agent } : {}),
      })
      .then((r) => openTask(c, k, r.id))
      .catch(() => undefined)
      .finally(() => setAsking(false));
  };
  const [rerunning, setRerunning] = createSignal(false);
  const rerun = (from: string): void => {
    setRerunning(true);
    void c
      .run(rerunFrom, { session: k, run: props.run.id, from })
      .then((r) => openTask(c, k, r.id))
      .catch(() => undefined)
      .finally(() => setRerunning(false));
  };
  const going = (): boolean => props.run.state === 'running';
  return (
    <Stack gap="0" grow part="workflows.debug">
      <Box padX="4" padY="2">
        {/* three pressed buttons, not the kit's Zag Tabs: Tabs here split Zag's shared helpers into chunks of their own,
            whose names in the first screen's preload list put the phone's first screen over its budget (ADR-0011) */}
        <Inline gap="1" part="workflows.debug.tabs" role="group" aria-label={t('wisp.workflows.debug.title')}>
          <For each={TABS}>
            {(v) => (
              <Button size="sm" variant="ghost" pressed={tab() === v} onClick={() => setTab(v)} part={`workflows.debug.tab.${v}`}>
                {t(`wisp.workflows.debug.${v}`)}
              </Button>
            )}
          </For>
        </Inline>
      </Box>
      <Box pad="4">
        <Show when={tab() === 'why'}>
          <WhyTab why={why()} loading={why.loading} inspect={inspect} />
        </Show>
        <Show when={tab() === 'timeline'}>
          <Show when={timeline()} fallback={<Stack gap="2"><Skeleton /><Skeleton /><Skeleton width="2/3" /></Stack>}>
            {(tl) => (
              <Stack gap="3">
                <TimeBars
                  part="workflows.debug.timeline"
                  label={t('wisp.workflows.debug.timeline')}
                  bars={bars(tl(), props.now)}
                  legend={[t('wisp.workflows.debug.waiting'), t('wisp.workflows.debug.working'), t('wisp.workflows.debug.critical')]}
                />
                <Show when={slowLine(tl())}>
                  {(l) => (
                    <Text part="workflows.debug.slow" size="sm" tone="muted">
                      {l()}
                    </Text>
                  )}
                </Show>
              </Stack>
            )}
          </Show>
        </Show>
        <Show when={tab() === 'step'}>
          <Stack gap="3">
            <Select
              part="workflows.debug.pick"
              size="sm"
              mono
              items={props.run.steps.map((s) => ({ value: s.id, label: s.id }))}
              value={node()}
              onChange={setPicked}
              placeholder={t('wisp.workflows.debug.step')}
            />
            <Show when={inspected()} fallback={<Stack gap="2"><Skeleton /><Skeleton /><Skeleton width="2/3" /></Stack>}>
              {(s) => <StepFacts s={s()} open={(task) => openTask(c, k, task)} />}
            </Show>
            <Wrap gap="2">
              <Button
                part="workflows.debug.rerun"
                size="sm"
                variant="secondary"
                disabled={going() || !node()}
                loading={rerunning()}
                onClick={() => rerun(node())}
                title={t('wisp.workflows.debug.rerunWhy')}
              >
                {t('wisp.workflows.debug.rerun', { step: node() })}
              </Button>
              <Button part="workflows.debug.askStep" size="sm" variant="ghost" loading={asking()} onClick={() => ask(node())}>
                {t('wisp.workflows.debug.ask')}
              </Button>
            </Wrap>
          </Stack>
        </Show>
      </Box>
      <Show when={tab() !== 'step'}>
        <Box padX="4" padY="3">
          <Inline gap="2">
            <Button part="workflows.debug.ask" size="sm" variant="primary" loading={asking()} onClick={() => ask()} title={t('wisp.workflows.debug.askWhy')}>
              {t('wisp.workflows.debug.ask')}
            </Button>
          </Inline>
        </Box>
      </Show>
    </Stack>
  );
}

function Label(props: { readonly children: string }): JSX.Element {
  return (
    <Text size="xs" tone="muted" weight="medium">
      {props.children}
    </Text>
  );
}

function WhyTab(props: { readonly why: Why | undefined; readonly loading: boolean; readonly inspect: (node: string) => void }): JSX.Element {
  return (
    <Show when={props.why} fallback={props.loading ? <Stack gap="2"><Skeleton /><Skeleton /><Skeleton width="2/3" /></Stack> : <Text tone="muted">{t('wisp.workflows.debug.noTrace')}</Text>}>
      {(w) => (
        <Stack gap="4">
          <Stack gap="1">
            <Label>{t('wisp.workflows.debug.happened')}</Label>
            <Show when={w().summary?.length} fallback={<Text size="sm">{t('wisp.workflows.debug.asWritten')}</Text>}>
              <For each={w().summary}>
                {(l) => (
                  <Text part="workflows.debug.summary" size="sm">
                    {l}
                  </Text>
                )}
              </For>
            </Show>
          </Stack>
          <Show when={w().warnings?.length}>
            <Stack gap="2">
              <Label>{t('wisp.workflows.debug.cause')}</Label>
              <For each={w().warnings}>
                {(l) => (
                  <Callout part="workflows.debug.warning" tone="warn" icon="warn">
                    {l}
                  </Callout>
                )}
              </For>
            </Stack>
          </Show>
          <Stack gap="1">
            <Label>{t('wisp.workflows.debug.steps')}</Label>
            <For each={w().steps}>
              {(s) => (
                <Inline gap="2" align="center">
                  <Pill tone={toneOf(s.state)} dot>
                    {s.node}
                  </Pill>
                  <Box grow>
                    <Text size="sm" tone="muted" truncate title={[s.summary, ...(s.reasons ?? [])].join('\n')}>
                      {s.summary.slice(s.node.length + 2) || s.state}
                    </Text>
                  </Box>
                  <Button part="workflows.debug.inspect" size="xs" variant="ghost" onClick={() => props.inspect(s.node)}>
                    {t('wisp.workflows.debug.inspect')}
                  </Button>
                </Inline>
              )}
            </For>
          </Stack>
        </Stack>
      )}
    </Show>
  );
}

function StepFacts(props: { readonly s: Inspected; readonly open: (task: string) => void }): JSX.Element {
  const s = (): Inspected => props.s;
  const prompt = (): string | undefined => [...(s().tries ?? [])].reverse().find((x) => x.prompt)?.prompt;
  const reads = (): string[] => (s().tries ?? []).flatMap((x) => (x.reads ?? []).map(readLine));
  const items = createMemo(() => [
    {
      label: t('wisp.workflows.debug.state'),
      value: (
        <Pill tone={toneOf(s().state)} dot>
          {s().state}
        </Pill>
      ),
    },
    ...(s().why
      ? [
          {
            label: t('wisp.workflows.debug.whyLabel'),
            value: <Text size="sm">{s().why}</Text>,
          },
        ]
      : []),
    ...(reads().length
      ? [
          {
            label: t('wisp.workflows.debug.read'),
            value: (
              <Stack gap="1">
                <For each={[...new Set(reads())]}>
                  {(l) => (
                    <Text size="sm" mono breakAnywhere>
                      {l}
                    </Text>
                  )}
                </For>
              </Stack>
            ),
          },
        ]
      : []),
    ...(s().readBy?.length
      ? [
          {
            label: t('wisp.workflows.debug.readBy'),
            value: (
              <Stack gap="1">
                <For each={s().readBy}>
                  {(r) => <Text size="sm" mono breakAnywhere>{`${r.node ?? ''} ${r.field ?? ''} ${r.path ?? ''} → ${short(r.got)}`}</Text>}
                </For>
              </Stack>
            ),
          },
        ]
      : []),
    ...(s().held?.length
      ? [
          {
            label: t('wisp.workflows.debug.held'),
            value: (
              <Text size="sm">
                {s()
                  .held?.map((h) => h.why)
                  .join('; ')}
              </Text>
            ),
          },
        ]
      : []),
    {
      label: t('wisp.workflows.debug.tries'),
      value: <Text size="sm" numeric>{`${s().attempts ?? 0}${s().cost ? ` · ${cents(s().cost ?? 0)}` : ''}`}</Text>,
    },
    ...(s().output !== null && s().output !== undefined
      ? [
          {
            label: t('wisp.workflows.debug.output'),
            value: (
              <Text size="sm" lines={3}>
                {short(s().output, 400)}
              </Text>
            ),
          },
        ]
      : []),
    ...(prompt()
      ? [
          {
            label: t('wisp.workflows.debug.prompt'),
            value: (
              <Text size="sm" mono lines={3} title={prompt() ?? ''}>
                {prompt()}
              </Text>
            ),
          },
        ]
      : []),
    ...(s().task
      ? [
          {
            label: t('wisp.workflows.debug.task'),
            value: (
              <Button size="xs" variant="link" onClick={() => props.open(s().task ?? '')}>
                {t('wisp.workflows.debug.openTask')}
              </Button>
            ),
          },
        ]
      : []),
  ]);
  return (
    <Stack gap="2">
      {/* a label over each value, not the kit's Facts: one more user of Facts split it into its own chunk, and its
          name in the first screen's preload list put the phone's first screen over budget (ADR-0011) */}
      <Stack gap="3" part="workflows.debug.facts">
        <For each={items()}>
          {(f) => (
            <Stack gap="1">
              <Text size="xs" tone="muted">
                {f.label}
              </Text>
              {f.value}
            </Stack>
          )}
        </For>
      </Stack>
      <Show when={s().note}>
        <Text size="sm" tone="muted">
          {s().note}
        </Text>
      </Show>
    </Stack>
  );
}
