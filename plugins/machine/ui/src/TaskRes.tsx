// A task's Resources (`shell.task:details`, under its usage lines): one line with the memory, CPU and disk the task
// takes on this computer, and a click opens the card that says what: the memory, CPU and disk as This computer's bars,
// then its processes (running now, left running; each one stoppable), its folder and build output (the build output
// deletable), and the commands it ran. Read from This computer's own snapshot row, watched passively (a task page never
// makes the peer measure), and actively while the card shows.

import { entityKey, type EntityKey, type PeerId, type PluginClient } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Button, Dialog, Inline, LoadRow, Section, Stack, Tabs, TaskDetailLine, Text, UsageHead, UsageList, UsageRow, useSignal } from '@wisp/ui';
import { For, Show, createMemo, createSignal, onCleanup, type JSX } from 'solid-js';
import { machineCommands, stopTask, stopTaskPids } from './commands.ts';
import { useHost, type Host } from './host.ts';
import { ageText, bareId, commandsRan, cpuShare, diskBytes, resLine, resTip, taskRes, tookText, type StepRow, type TaskRes as Res } from './task-res.ts';
import { SNAPSHOT, SNAPSHOT_TOPIC, THIS, type MachineSnapshot } from './types.ts';
import { clock, pctText, shortCommand, size, stoppedSay } from './view.ts';
import './i18n/lazy.ts';

interface Ask {
  readonly title: string;
  readonly body: string;
  readonly ok: string;
  readonly run: () => void;
}

/** While the card shows, the peer samples every 10 s for 30 s after each read: one read a little sooner keeps it going. */
const READ_MS = 25_000;

export default function TaskResources(props: ExtensionProps): JSX.Element {
  const host = useHost(props.client);
  const key = (): string | undefined => props.id ?? props.session?.()?.id;
  // a phone has no details column (the usage lines show in the wide one only): This computer says it there
  return (
    <Show when={!host.platform.phone && key()} keyed>
      {(k) => <Line client={props.client} host={host} k={k as EntityKey} />}
    </Show>
  );
}

function Line(props: { readonly client: PluginClient; readonly host: Host; readonly k: EntityKey }): JSX.Element {
  const t = props.client.t;
  const peer = props.k.slice(0, props.k.indexOf(':')) as PeerId;
  const id = bareId(props.k);
  const owner = props.client.scope.child('machine.task');
  onCleanup(() => owner.dispose());
  // passive: an open task doesn't make the peer sample (it samples anyway while something runs)
  props.client.watch(peer, SNAPSHOT_TOPIC, owner, { passive: true });
  const snap = useSignal(props.client.entities.row<MachineSnapshot>(SNAPSHOT, entityKey(peer, THIS)));
  const res = createMemo(() => taskRes(snap() as MachineSnapshot | undefined, id));
  const [open, setOpen] = createSignal(false);
  return (
    <>
      <Show when={res()}>
        {(r) => <TaskDetailLine icon="laptop" text={resLine(r(), t)} title={resTip(r(), t)} part="machine.task.line" onClick={() => setOpen(true)} />}
      </Show>
      <Show when={open()}>
        <Card client={props.client} host={props.host} peer={peer} k={props.k} id={id} snap={() => snap() as MachineSnapshot | undefined} close={() => setOpen(false)} />
      </Show>
    </>
  );
}

interface CardProps {
  readonly client: PluginClient;
  readonly host: Host;
  readonly peer: PeerId;
  readonly k: EntityKey;
  readonly id: string;
  readonly snap: () => MachineSnapshot | undefined;
  readonly close: () => void;
}

function Card(props: CardProps): JSX.Element {
  const t = props.client.t;
  const cmds = machineCommands(props.peer);
  const stopPids = stopTaskPids(props.peer);
  // watched for real while it shows: the peer samples, and a read now gives a reading at once
  const owner = props.client.scope.child('machine.task.card');
  onCleanup(() => owner.dispose());
  props.client.watch(props.peer, SNAPSHOT_TOPIC, owner);
  const read = (): void => void props.client.run(cmds.read, {}).catch(() => {});
  read();
  owner.interval(READ_MS, read);
  const [now, setNow] = createSignal(props.host.now());
  owner.interval(10_000, () => setNow(props.host.now()));
  const res = createMemo(() => taskRes(props.snap(), props.id));
  const [ask, setAsk] = createSignal<Ask | undefined>();
  const [tab, setTab] = createSignal('procs');
  const [going, setGoing] = createSignal(false);
  const session = (): { title?: string; state?: string } | undefined => props.client.entities.peek<{ title?: string; state?: string }>('session', props.k);
  const title = (): string => session()?.title || t('machine.res.untitled');

  // the commands it ran: its turns' run steps (the task's topic is watched by its page, so they're here)
  const turns = useSignal(props.client.entities.list<{ id: string; session_id: string; status?: string }>('turn'));
  const steps = useSignal(props.client.entities.list<StepRow | readonly StepRow[]>('event'));
  const ran = createMemo(() => {
    const mine = turns().filter((x) => x.session_id === props.id || x.session_id === props.k);
    return commandsRan(steps(), new Set(mine.map((x) => x.id)), new Set(mine.filter((x) => x.status === 'running').map((x) => x.id)));
  });

  const stop = (pids: readonly number[]): void => {
    if (pids.length === 0) return;
    props.client
      .run(stopPids, { pids })
      .then((out) => {
        const s = stoppedSay(pids.length, out?.refused ?? 0, t);
        if (s.ok) props.host.toast.success(s.text);
        else props.host.toast.error(s.text);
      })
      .catch(() => {}); // refused: the runner's toast says why, and the rows come back with the rollback
  };
  const askStop = (pids: readonly number[], what: string): void => {
    setAsk({ title: t('machine.res.stopTitle', { what }), body: t('machine.res.stopBody'), ok: t('machine.act.stop'), run: () => stop(pids) });
  };
  const askStopTask = (): void => {
    setAsk({
      title: t('machine.stop.title', { what: title() }),
      body: t('machine.stop.body'),
      ok: t('machine.act.stop'),
      run: () => void props.client.run(stopTask, { id: props.k }).catch(() => {}),
    });
  };
  const deleteBuild = (bytes: number): void => {
    setGoing(true);
    props.client
      .run(cmds.cleanBuild, { build: true, ids: [props.id] })
      .then(() => {
        props.host.toast.success(t('machine.build.going', { size: size(bytes) }));
        read();
      })
      .catch(() => setGoing(false));
  };
  const askBuild = (bytes: number): void => {
    setAsk({ title: t('machine.res.buildTitle', { size: size(bytes) }), body: t('machine.res.buildBody'), ok: t('machine.act.delete'), run: () => deleteBuild(bytes) });
  };

  const memRow = (r: Res): JSX.Element => (
    <LoadRow
      name={t('machine.res.memory')}
      share={r.memTotal > 0 ? Math.min(1, r.rss / r.memTotal) : 0}
      value={r.memTotal > 0 ? t('machine.res.of', { n: size(r.rss) || '0 MB', total: size(r.memTotal) }) : size(r.rss)}
      part="machine.task.memory"
    />
  );
  const cpuRow = (r: Res): JSX.Element => (
    <LoadRow name={t('machine.res.cpuName')} share={cpuShare(r)} value={t('machine.res.cores', { pct: pctText(cpuShare(r) * 100), count: r.cores })} tone="warn" part="machine.task.cpu" />
  );
  const diskRow = (r: Res): JSX.Element => {
    const b = diskBytes(r);
    const total = r.diskTotal;
    return (
      <LoadRow
        name={t('machine.res.diskName')}
        share={b !== null && total ? Math.min(1, b / total) : 0}
        value={b === null ? t('machine.res.notSized') : t('machine.res.folder', { size: size(b) })}
        {...(r.folder?.build ? { sub: t('machine.res.buildSub', { size: size(r.folder.build) }) } : {})}
        tone="neutral"
        part="machine.task.disk"
      />
    );
  };

  const procsTab = (r: Res): JSX.Element => {
    const mine = (): readonly number[] => r.procs.filter((p) => !p.root).map((p) => p.pid);
    return (
      <Stack gap="8">
        <Show when={r.procs.length > 0}>
          <Section
            title={t('machine.res.runningNow', { count: r.running?.procs ?? r.procs.length })}
            description={t('machine.res.runningDesc')}
            part="machine.task.running"
            actions={
              <Show when={mine().length > 1}>
                <Button variant="ghost" size="sm" tone="bad" onClick={() => askStop(mine(), t('machine.res.allOf', { count: mine().length }))}>
                  {t('machine.act.stopAll')}
                </Button>
              </Show>
            }
          >
            <UsageList>
              <UsageHead labels={[t('machine.col.ram'), t('machine.col.cpu')]} />
              <For each={r.procs}>
                {(p) => (
                  <UsageRow
                    title={p.root ? t('machine.res.agent') : shortCommand(p.command)}
                    tip={p.command}
                    mono={!p.root}
                    sub={t('machine.res.procMeta', { age: ageText(p.since, now()), pid: p.pid })}
                    cells={[
                      { label: t('machine.col.ram'), value: size(p.rss) },
                      { label: t('machine.col.cpu'), value: pctText(p.cpu) },
                    ]}
                    actions={
                      p.root ? (
                        <Button variant="ghost" size="xs" tone="bad" onClick={askStopTask}>
                          {t('machine.res.stopTask')}
                        </Button>
                      ) : (
                        <Button variant="ghost" size="xs" tone="bad" onClick={() => askStop([p.pid], shortCommand(p.command))}>
                          {t('machine.act.stop')}
                        </Button>
                      )
                    }
                  />
                )}
              </For>
            </UsageList>
          </Section>
        </Show>
        <Show when={r.left.length > 0}>
          <Section
            title={t('machine.res.leftTitle', { count: r.left.length })}
            description={t('machine.res.leftDesc')}
            part="machine.task.left"
            actions={
              <Show when={r.left.length > 1}>
                <Button variant="ghost" size="sm" tone="bad" onClick={() => askStop(r.left.map((l) => l.pid), t('machine.res.allOf', { count: r.left.length }))}>
                  {t('machine.act.stopAll')}
                </Button>
              </Show>
            }
          >
            <UsageList>
              <UsageHead labels={[t('machine.col.ram'), t('machine.col.cpu')]} />
              <For each={r.left}>
                {(l) => (
                  <UsageRow
                    title={shortCommand(l.command)}
                    tip={l.command}
                    mono
                    sub={t('machine.res.procMeta', { age: ageText(l.since, now()), pid: l.pid })}
                    cells={[
                      { label: t('machine.col.ram'), value: size(l.rss) },
                      { label: t('machine.col.cpu'), value: pctText(l.cpu) },
                    ]}
                    actions={
                      <Button variant="ghost" size="xs" tone="bad" onClick={() => askStop([l.pid], shortCommand(l.command))}>
                        {t('machine.act.stop')}
                      </Button>
                    }
                  />
                )}
              </For>
            </UsageList>
          </Section>
        </Show>
        <Show when={r.procs.length === 0 && r.left.length === 0}>
          <Text as="p" tone="muted" size="sm">
            {t('machine.res.noProcs')}
          </Text>
        </Show>
      </Stack>
    );
  };

  const diskTab = (r: Res): JSX.Element => {
    const f = r.folder;
    const build = f?.build ?? 0;
    const busy = f?.busy === true || r.running !== undefined;
    return (
      <Section title={t('machine.res.diskTitle')} description={t('machine.res.diskDesc')} part="machine.task.space">
        <UsageList>
          <UsageHead labels={[t('machine.col.size')]} />
          <UsageRow
            title={t('machine.res.folderRow')}
            sub={t('machine.res.folderSub')}
            cells={[{ label: t('machine.col.size'), value: diskBytes(r) === null ? '—' : size(diskBytes(r)) }]}
          />
          <UsageRow
            title={t('machine.res.buildRow')}
            sub={busy && build > 0 ? t('machine.res.buildBusy') : t('machine.res.buildSubRow')}
            cells={[{ label: t('machine.col.size'), value: f?.build === null || f === undefined ? '—' : build > 0 ? size(build) : t('machine.res.none') }]}
            busy={going()}
            actions={
              <Show when={build > 0}>
                <Button variant="ghost" size="xs" tone="bad" disabled={busy} loading={going()} onClick={() => askBuild(build)}>
                  {t('machine.act.delete')}
                </Button>
              </Show>
            }
          />
        </UsageList>
      </Section>
    );
  };

  const ranTab = (): JSX.Element => (
    <Show
      when={ran().length > 0}
      fallback={
        <Text as="p" tone="muted" size="sm">
          {t('machine.res.noRan')}
        </Text>
      }
    >
      <Section title={t('machine.res.ranTitle', { count: ran().length })} description={t('machine.res.ranDesc')} part="machine.task.ran">
        <UsageList>
          <UsageHead labels={[t('machine.col.took')]} />
          <For each={ran()}>
            {(x) => (
              <UsageRow
                title={x.command}
                mono
                sub={[x.at === null ? '' : clock(x.at, now()), x.what ?? ''].filter(Boolean).join(' · ')}
                cells={[{ label: t('machine.col.took'), value: x.running ? t('machine.res.runningWord') : x.took === null ? '—' : tookText(x.took) }]}
              />
            )}
          </For>
        </UsageList>
      </Section>
    </Show>
  );

  return (
    <>
      <Dialog open size="md" title={t('machine.res.title', { title: title() })} description={t('machine.res.desc')} onOpenChange={(o) => !o && props.close()} part="machine.task.card">
        <Show
          when={res()}
          fallback={
            <Text as="p" tone="muted" size="sm">
              {t('machine.res.nothing')}
            </Text>
          }
        >
          {(r) => (
            <Stack gap="8">
              <Stack gap="0" part="machine.task.loads">
                {memRow(r())}
                {cpuRow(r())}
                {diskRow(r())}
              </Stack>
              <Tabs
                value={tab()}
                onChange={setTab}
                aria-label={t('machine.res.tabs')}
                part="machine.task.tabs"
                items={[
                  { value: 'procs', label: t('machine.res.tabProcs', { count: r().procs.length + r().left.length }), content: procsTab(r()) },
                  { value: 'disk', label: t('machine.res.tabDisk'), content: diskTab(r()) },
                  { value: 'ran', label: t('machine.res.tabRan', { count: ran().length }), content: ranTab() },
                ]}
              />
            </Stack>
          )}
        </Show>
      </Dialog>
      <Show when={ask()}>
        {(a) => (
          <Dialog
            open
            role="alertdialog"
            size="sm"
            title={a().title}
            description={a().body}
            onOpenChange={(o) => !o && setAsk(undefined)}
            footer={
              <Inline gap="4" justify="end">
                <Button variant="ghost" onClick={() => setAsk(undefined)}>
                  {t('machine.ask.cancel')}
                </Button>
                <Button
                  variant="primary"
                  tone="bad"
                  onClick={() => {
                    a().run();
                    setAsk(undefined);
                  }}
                >
                  {a().ok}
                </Button>
              </Inline>
            }
          />
        )}
      </Show>
    </>
  );
}
