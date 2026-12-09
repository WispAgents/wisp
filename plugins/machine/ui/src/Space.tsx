// The Space tab: the disk as one bar (build output, wisp's folders, everything else, free), the build output folder by
// folder (ADR-0144: it goes, the folders and their changes stay), Free up space (design/machine-page.md §4) and the
// harnesses' own folders (design/machine.md "Harness data"): the reclaim groups safest first. Review opens Settings → Worktrees, Remove sends
// the group's ids (asking first for the folders no task knows). Harness folders hold sign-ins:
// only the removable files (crash dumps, stale temp files) go, and each harness says how to keep
// less with its own CLI.

import type { PluginClient } from '@wisp/client';
import { Button, Each, Inline, Section, StackedMeter, Text, UsageList, UsageRow, UsageSkeleton, UsageSteps, type UsageStepState } from '@wisp/ui';
import { For, Show, createEffect, createMemo, createSignal, untrack, type JSX } from 'solid-js';
import { machineCommands } from './commands.ts';
import type { MachineData } from './data.ts';
import type { Host } from './host.ts';
import type { BuildFolder, HarnessGroup, ReclaimFolder, ReclaimKind } from './types.ts';
import { RECLAIM_ORDER, buildGroup, diskParts, goingView, groupFolders, reclaimRows, size, stepWindow, type GoingView, type ReclaimRow } from './view.ts';
import './i18n/lazy.ts';

interface Props {
  readonly client: PluginClient;
  readonly host: Host;
  readonly data: MachineData;
  readonly confirm: (o: { title: string; body: string; ok: string; run: () => void }) => void;
  /** Settings → Worktrees (with the Left over filter for folders no task knows) */
  readonly review: (filter: 'all' | 'left') => void;
}

/** The disk as one bar, its free space above it. */
export function DiskSpace(props: Pick<Props, 'client' | 'data'>): JSX.Element {
  const t = props.client.t;
  const parts = createMemo(() => diskParts(props.data.snap(), t));
  const disk = (): { free: number; total: number } | undefined => props.data.snap()?.disk;
  return (
    <Section title={t('machine.space.title')} part="machine.disk">
      <Show when={disk()} fallback={<UsageSkeleton cols={1} />}>
        {(d) => (
          <>
            <Inline gap="2" align="baseline">
              <Text size="xl" weight="semibold" numeric>
                {size(d().free) || '—'}
              </Text>
              <Text tone="muted" size="sm" numeric>
                {t('machine.space.of', { total: size(d().total) })}
              </Text>
            </Inline>
            <StackedMeter
              label={t('machine.gauge.disk')}
              valueText={t('machine.space.freeOf', { free: size(d().free), total: size(d().total) })}
              segments={parts()}
              rest={t('machine.space.part.free', { size: size(d().free) })}
              part="machine.disk.bar"
            />
          </>
        )}
      </Show>
    </Section>
  );
}

/** Build output, folder by folder, the biggest first: Remove on each, and Remove all. A row says Removing… from the
 * click until it leaves the snapshot (the peer samples again the moment the clean-up ends, and the bar's free space
 * grows then); a refusal puts it back and the runner's toast says why. */
export function BuildOutput(props: Props): JSX.Element {
  const t = props.client.t;
  const cmds = machineCommands(props.data.peer);
  const group = createMemo(() => buildGroup(props.data.snap()));
  // the folders being removed, by id: Removing… on their rows, and gone from here once the snapshot drops them
  const [going, setGoing] = createSignal<ReadonlySet<string>>(new Set());
  createEffect(() => {
    const here = new Set((group()?.folders ?? []).map((f) => f.id));
    const left = [...untrack(going)].filter((id) => here.has(id));
    if (left.length !== untrack(going).size) setGoing(new Set(left));
  });
  const isGoing = (ids: readonly string[]): boolean => ids.length > 0 && ids.every((id) => going().has(id));
  // the biggest on their own lines; the small ones (dozens of 5 MB node_modules) as one line with one Remove
  const split = createMemo(() => {
    const all = group()?.folders ?? [];
    const shown = all.filter((f, i) => i < BUILD_ROWS && f.bytes >= BUILD_ROW_MIN);
    return { shown, rest: all.slice(shown.length) };
  });
  const send = (folders: readonly BuildFolder[]): void => {
    const ids = folders.filter((f) => !f.leftover).map((f) => f.id);
    const leftovers = folders.filter((f) => f.leftover).map((f) => f.id);
    const bytes = folders.reduce((n, f) => n + f.bytes, 0);
    const keys = folders.map((f) => f.id);
    setGoing((s) => new Set([...s, ...keys]));
    props.client
      // ids always named, even none: without them the server takes every task's
      .run(cmds.cleanBuild, { build: true, ids, ...(leftovers.length && { leftovers }) })
      .then(() => {
        props.host.toast.success(t('machine.build.going', { size: size(bytes) }));
        // the peer samples every 10 s for a while: the folders' new sizes and the disk's free space follow at once
        void props.client.run(cmds.read, {}).catch(() => {});
      })
      .catch(() => setGoing((s) => new Set([...s].filter((k) => !keys.includes(k))))); // refused: the runner's toast says why
  };
  return (
    <Show when={group()}>
      {(g) => (
        <Section
          title={t('machine.build.title')}
          description={t('machine.build.desc')}
          part="machine.build"
          actions={
            <Button variant="ghost" size="sm" loading={isGoing(g().folders.map((f) => f.id))} onClick={() => send(g().folders)}>
              {t('machine.build.all', { size: size(g().bytes) })}
            </Button>
          }
        >
          <UsageList>
            <Each items={split().shown} key={(f) => f.id}>
              {(f) => (
                <UsageRow
                  title={f().title}
                  mono={f().leftover}
                  busy={going().has(f().id)}
                  sub={
                    going().has(f().id)
                      ? t('machine.build.removing')
                      : f().leftover
                        ? f().only
                          ? t('machine.build.leftoverWork', { count: f().only ?? 0 })
                          : t('machine.build.leftover')
                        : t('machine.build.task')
                  }
                  cells={[{ label: t('machine.col.folder'), value: size(f().bytes) }]}
                  actions={
                    <Button variant="ghost" size="xs" loading={going().has(f().id)} onClick={() => send([f()])}>
                      {t('machine.act.remove')}
                    </Button>
                  }
                />
              )}
            </Each>
            <Show when={split().rest.length > 0}>
              <UsageRow
                title={t('machine.build.more', { count: split().rest.length })}
                busy={isGoing(split().rest.map((f) => f.id))}
                {...(isGoing(split().rest.map((f) => f.id)) && { sub: t('machine.build.removing') })}
                cells={[{ label: t('machine.col.folder'), value: size(split().rest.reduce((n, f) => n + f.bytes, 0)) }]}
                actions={
                  <Button variant="ghost" size="xs" loading={isGoing(split().rest.map((f) => f.id))} onClick={() => send(split().rest)}>
                    {t('machine.act.remove')}
                  </Button>
                }
                part="machine.build.more"
              />
            </Show>
          </UsageList>
        </Section>
      )}
    </Show>
  );
}

/** Build output folders on their own line: the biggest, at most this many, each at least `BUILD_ROW_MIN`. */
const BUILD_ROWS = 8;
const BUILD_ROW_MIN = 50 * 1024 ** 2;

/** A group Remove was clicked on: kept here (not in the snapshot) until it ended and said so for `ENDED_MS`. */
interface Going {
  readonly row: ReclaimRow;
  readonly folders: readonly ReclaimFolder[];
  /** the clean-up got to its folders once */
  readonly seen: boolean;
  /** when it ended (the row then says Freed, and leaves `ENDED_MS` on) */
  readonly ended: number | null;
}

/** how long an ended group says Freed before it leaves */
const ENDED_MS = 3_000;

/** Free up space: the groups safest first. Remove keeps the row and lists its folders under it, each ticked off as it
 * goes (the peer's `cleaning`), with how many and how much are left; when it ends the row says what it freed, then
 * leaves. A refusal puts the row back as it was and the runner's toast says why. */
export function FreeUp(props: Props): JSX.Element {
  const t = props.client.t;
  const cmds = machineCommands(props.data.peer);
  const groups = createMemo(() => reclaimRows(props.data.snap(), t));
  const [going, setGoing] = createSignal<ReadonlyMap<ReclaimKind, Going>>(new Map());
  const patch = (kind: ReclaimKind, f: (g: Going) => Going | undefined): void => {
    setGoing((m) => {
      const g = m.get(kind);
      if (!g) return m;
      const next = new Map(m);
      const v = f(g);
      if (v) next.set(kind, v);
      else next.delete(kind);
      return next;
    });
  };
  const views = createMemo(() => {
    const snap = props.data.snap();
    const out = new Map<ReclaimKind, GoingView>();
    for (const [kind, g] of going()) {
      const here = snap?.reclaim.find((x) => x.kind === kind);
      const gone = !!snap && !(here && g.folders.some((f) => here.ids.includes(f.id)));
      out.set(kind, goingView(g.folders, snap?.cleaning, g.seen, gone));
    }
    return out;
  });
  // what each view learnt goes back into its group: seen once, ended once (then it leaves on a timer)
  createEffect(() => {
    for (const [kind, v] of views()) {
      const g = untrack(going).get(kind);
      if (!g) continue;
      if (v.seen && !g.seen) patch(kind, (x) => ({ ...x, seen: true }));
      if (v.ended && g.ended === null) {
        patch(kind, (x) => ({ ...x, ended: props.host.now() }));
        props.client.scope.timeout(ENDED_MS, () => patch(kind, () => undefined));
      }
    }
  });
  // the groups as shown: the snapshot's, a removed one in its place (or where it was) until it leaves
  const rows = createMemo(() => {
    const shown = new Map(groups().map((g) => [g.kind, g] as const));
    for (const [kind, g] of going()) shown.set(kind, g.row);
    return RECLAIM_ORDER.flatMap((k) => shown.get(k) ?? []);
  });
  // what's left to give back: the groups not touched, and of a group going, what it has still to remove (it counts down)
  const sum = createMemo(() => {
    const rest = groups().reduce((n, g) => n + (going().has(g.kind) ? 0 : g.bytes), 0);
    return [...views().values()].reduce((n, v) => n + (v.ended ? 0 : v.leftBytes), rest);
  });
  const remove = (g: ReclaimRow): void => {
    const folders = groupFolders(g).filter((f) => g.ids.includes(f.id));
    // biggest first, as listed: the clean-up takes them in this order, so the list ticks off top to bottom
    const ids = folders.length === g.ids.length ? folders.map((f) => f.id) : g.ids;
    const run = (): void => {
      setGoing((m) => new Map(m).set(g.kind, { row: g, folders: folders.length ? folders : groupFolders(g), seen: false, ended: null }));
      void props.client
        .run(cmds.clean, g.kind === 'leftover' ? { leftovers: ids } : { ids })
        .then((r) => {
          if (r.queued > 0) return;
          // nothing could go (each in use again): the row comes back as it was
          patch(g.kind, () => undefined);
          props.host.toast.show(t('machine.free.none'));
        })
        .catch(() => patch(g.kind, () => undefined)); // refused: the row comes back and the runner's toast says why
    };
    if (g.safe) return run();
    props.confirm({ title: t('machine.free.confirmTitle', { label: g.label }), body: t('machine.free.confirmBody'), ok: t('machine.act.remove'), run });
  };
  // nothing left once every row is gone or done; a row whose folders aren't sized yet says no size rather than "1 KB"
  const description = (): string => {
    if (!props.data.snap()) return '';
    if (!rows().some((g) => !views().get(g.kind)?.ended)) return t('machine.free.nothing');
    return sum() > 0 ? t('machine.free.sum', { size: size(sum()) }) : '';
  };
  const states = (): Record<UsageStepState, string> => ({
    done: t('machine.free.step.done'),
    now: t('machine.free.step.now'),
    wait: t('machine.free.step.wait'),
    kept: t('machine.free.step.kept'),
  });
  const next = (): string => {
    const days = props.data.snap()?.cleanup ?? '7';
    return days === 'off' ? t('machine.free.off') : t('machine.free.next', { days });
  };
  return (
    <Section title={t('machine.free.title')} description={description()} part="machine.freeUp">
      <UsageList>
        <Show when={props.data.snap()} fallback={<For each={[0, 1]}>{() => <UsageSkeleton cols={1} />}</For>}>
          <Each items={rows()} key={(g) => g.key}>
            {(g) => {
              const v = (): GoingView | undefined => views().get(g().kind);
              const steps = createMemo(() => {
                const w = v();
                if (!w) return { shown: [], more: 0 };
                const win = stepWindow(w.folders);
                return {
                  shown: win.shown.map((r) => ({ key: r.folder.id, label: t('machine.free.folder', { title: r.folder.title, size: size(r.folder.bytes) || '—' }), state: r.state })),
                  more: win.more,
                };
              });
              const title = (): string => {
                const w = v();
                if (!w) return g().label;
                if (w.ended) return t(w.freed === 1 ? 'machine.free.freed.one' : 'machine.free.freed.other', { size: size(w.freedBytes) || '0 KB', count: w.freed });
                return t('machine.free.removing', { label: g().label });
              };
              const sub = (): string => {
                const w = v();
                if (!w) return g().safe ? t('machine.free.safe') : t('machine.free.unsafe');
                if (w.ended) return w.kept ? t(w.kept === 1 ? 'machine.free.kept.one' : 'machine.free.kept.other', { count: w.kept }) : '';
                if (!w.seen) return t('machine.free.starting');
                return t('machine.free.toGo', { count: w.left, size: size(w.leftBytes) || '0 KB' });
              };
              return (
                <UsageRow
                  title={title()}
                  sub={sub()}
                  {...(v() && !v()?.ended && { working: t('machine.free.step.now') })}
                  open={!!v()}
                  cells={[{ label: t('machine.col.folder'), value: size(g().bytes) }]}
                  actions={
                    <Show
                      when={!v()}
                      fallback={
                        <Show when={!v()?.ended}>
                          <Button variant="ghost" size="xs" disabled>
                            {t('machine.build.removing')}
                          </Button>
                        </Show>
                      }
                    >
                      <Button variant="ghost" size="xs" onClick={() => props.review(g().kind === 'leftover' ? 'left' : 'all')}>
                        {t('machine.act.review')}
                      </Button>
                      <Button variant="ghost" size="xs" {...(!g().safe && { tone: 'bad' as const })} onClick={() => remove(g())}>
                        {t('machine.act.remove')}
                      </Button>
                    </Show>
                  }
                >
                  <Show when={v()}>
                    <UsageSteps
                      steps={steps().shown}
                      states={states()}
                      {...(steps().more > 0 && { more: t('machine.free.more', { count: steps().more }) })}
                      part="machine.freeUp.folders"
                    />
                  </Show>
                </UsageRow>
              );
            }}
          </Each>
        </Show>
      </UsageList>
      <Text as="p" tone="muted" size="xs">
        {next()}
      </Text>
    </Section>
  );
}

export function HarnessData(props: Props): JSX.Element {
  const t = props.client.t;
  const cmds = machineCommands(props.data.peer);
  // what's being removed, each on its own: one harness's Remove puts only its row and button in waiting ('*': all)
  const [busy, setBusy] = createSignal<ReadonlySet<string>>(new Set());
  const isBusy = (id: string): boolean => busy().has(id) || busy().has('*');
  const group = createMemo(() => props.data.snap()?.reclaim.find((g): g is HarnessGroup => g.kind === 'harness'));
  const clean = async (ids?: readonly string[]): Promise<void> => {
    const keys = ids ?? ['*'];
    setBusy((s) => new Set([...s, ...keys]));
    try {
      const r = await props.client.run(cmds.harnessClean, ids ? { ids } : {});
      props.host.toast.success(t('machine.harness.freed', { size: size(r.freed) }));
    } catch {
      // refused: the runner's toast says why
    } finally {
      setBusy((s) => new Set([...s].filter((k) => !keys.includes(k))));
    }
  };
  return (
    <Show when={group()}>
      {(g) => (
        <Section
          title={t('machine.harness.title')}
          description={t('machine.harness.desc', { size: size(g().total) })}
          part="machine.harness"
          actions={
            <Show when={g().bytes > 0}>
              <Button variant="ghost" size="sm" loading={busy().has('*')} onClick={() => void clean()}>
                {t('machine.act.remove')}
              </Button>
            </Show>
          }
        >
          <UsageList>
            <Each items={g().harnesses} key={(h) => h.id}>
              {(h) => (
                <UsageRow
                  busy={isBusy(h().id)}
                  title={h().name}
                  sub={h().removable.bytes > 0 ? t('machine.harness.removable', { size: size(h().removable.bytes) }) : h().how || t('machine.harness.nothing')}
                  cells={[{ label: t('machine.col.folder'), value: size(h().bytes) }]}
                  actions={
                    <Show when={h().removable.bytes > 0}>
                      <Button variant="ghost" size="xs" loading={isBusy(h().id)} onClick={() => void clean([h().id])}>
                        {t('machine.act.remove')}
                      </Button>
                    </Show>
                  }
                />
              )}
            </Each>
          </UsageList>
        </Section>
      )}
    </Show>
  );
}
