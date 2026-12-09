// Apps from My Stuff pinned on Home (v1 split.js paintPanes, panes.js paneNode/start/onMessage): "Panes N", then each
// app in a tile (side by side) or a row that opens it as a page (stacked). An app runs where Launch runs it (its own
// port), in a sandboxed frame inside a script-less wrapper whose CSP stops it navigating away; it reaches wisp only
// through messages, each checked against what you allowed (panes/host.ts). Stacked, a pane starts only once its row
// is opened, then stays (moving a frame would reload the app).
import { createEffect, createMemo, createResource, createSignal, For, Show, type JSX } from 'solid-js';
import type { EntityKey, PluginClient } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { useShell } from '@wisp/shell';
import { AppFrame, HomePanes as HomePanesView, PaneOff, PaneRow, PaneView, useSignal, type AppFrameController } from '@wisp/ui';
import { launchApp } from './commands.ts';
import { useEntries, type Entry } from './items.ts';
import { paneFrameCsp } from './panes/bridge.ts';
import { paneNeed } from './panes/grant.ts';
import { useAppBridge, useTasks } from './panes/use-bridge.ts';
import { PaneCards, pinsOf } from './pins.tsx';
import type { PaneWhere, TaskRow } from './types.ts';
import './i18n/lazy.ts';

const LOOPBACK = /^(localhost|127\.\d+\.\d+\.\d+|\[::1\])$/;

export default function HomePanes(props: ExtensionProps): JSX.Element {
  const c = props.client;
  const shell = useShell();
  const say = (k: string, v?: Readonly<Record<string, string | number>>): string => c.t(k, v);
  const nav = useSignal(shell.nav);
  const entries = useEntries(c);
  const pins = pinsOf(c);
  const items = createMemo(() => entries().map((e) => e.it));
  const pinned = createMemo((): Entry[] => {
    const at = pins.at('home', items());
    return at.map((it) => entries().find((e) => e.it.id === it.id)).filter((e): e is Entry => !!e);
  });
  // keyed by the app's id: a row update (launching sets `running`) never remounts a pane, so it never launches again
  const ids = createMemo(() => pinned().map((e) => e.it.id), undefined, { equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]) });
  const entryOf = (id: string): Entry | undefined => pinned().find((e) => e.it.id === id);
  const stacked = (): boolean => nav().layout === 'stack';
  // stacked: the pane open as a page, and the ones opened before (their frames stay)
  const [page, setPage] = createSignal<string | undefined>();
  const [made, setMade] = createSignal<ReadonlySet<string>>(new Set());
  const open = (id: string): void => {
    setMade(new Set([...made(), id]));
    setPage(id);
  };
  createEffect(() => {
    const p = page();
    if (p && !pinned().some((e) => e.it.id === p)) setPage(undefined); // unpinned while open
  });
  return (
    <Show when={pinned().length > 0}>
      <PinnedHomePanes client={c} say={say} pinned={pinned} ids={ids} entryOf={entryOf} stacked={stacked} made={made} page={page} setPage={setPage} open={open} />
    </Show>
  );
}

/** Mounted only when at least one app is pinned on Home so idle/streaming tasks never run `useTasks` across 5k sessions. */
function PinnedHomePanes(props: {
  readonly client: PluginClient;
  readonly say: (k: string, v?: Readonly<Record<string, string | number>>) => string;
  readonly pinned: () => readonly Entry[];
  readonly ids: () => readonly string[];
  readonly entryOf: (id: string) => Entry | undefined;
  readonly stacked: () => boolean;
  readonly made: () => ReadonlySet<string>;
  readonly page: () => string | undefined;
  readonly setPage: (id: string | undefined) => void;
  readonly open: (id: string) => void;
}): JSX.Element {
  const tasks = useTasks(props.client);
  return (
    <>
      <HomePanesView
        heading={props.say('stuff.panes.heading')}
        count={props.pinned().length}
        stacked={props.stacked()}
        rows={<For each={props.pinned()}>{(e) => <PaneRow name={e.it.title} need={needWords(e, props.say)} onOpen={() => props.open(e.it.id)} />}</For>}
      >
        <For each={props.ids()}>
          {(id) => (
            <Show when={(!props.stacked() || props.made().has(id) || props.page() === id) && props.entryOf(id)}>
              {(e) => <Pane client={props.client} where="home" entry={e()} tasks={tasks} open={props.stacked() && props.page() === id} onBack={props.stacked() ? () => props.setPage(undefined) : undefined} />}
            </Show>
          )}
        </For>
      </HomePanesView>
      <PaneCards client={props.client} />
    </>
  );
}

const needWords = (e: Entry, say: (k: string) => string): string | undefined => {
  const k = paneNeed(e.it);
  return k ? say(k) : undefined;
};

/** One pinned app: on Home, or beside a task (`task`: its id, which the pane hears as wisp.context). */
export function Pane(props: {
  readonly client: PluginClient;
  readonly where: PaneWhere;
  readonly task?: string;
  readonly entry: Entry;
  readonly tasks: () => readonly TaskRow[];
  readonly open: boolean;
  readonly onBack: (() => void) | undefined;
}): JSX.Element {
  const c = props.client;
  const shell = useShell();
  const say = (k: string, v?: Readonly<Record<string, string | number>>): string => c.t(k, v);
  const pins = pinsOf(c);
  const key = (): EntityKey => props.entry.key;
  const it = () => props.entry.it;
  // Launch: where wisp serves it. Off this computer, a 127.0.0.1 address is no address of yours (v1 addressOf).
  const [launched, { refetch }] = createResource(() => c.run(launchApp, { key: key(), id: it().id }));
  // this page on the computer with wisp (127.0.0.1, localhost): only then is the app's own address yours
  const here = typeof document !== 'undefined' && LOOPBACK.test(new URL(document.URL).hostname);
  const url = (): string | undefined => launched()?.url;
  const origin = (): string | undefined => {
    const u = url();
    try {
      return u ? new URL(u).origin : undefined;
    } catch {
      return undefined;
    }
  };
  let frame: AppFrameController | undefined;
  const taskRow = (): TaskRow | null => (props.task ? (props.tasks().find((s) => s.id === props.task) ?? null) : null);
  // its calls, answered as in every frame an app shows in (panes/use-bridge.ts); a write only while it's still pinned
  const bridge = useAppBridge({ client: c, entry: () => props.entry, where: props.where, task: () => props.task, tasks: props.tasks, live: () => pins.pinned(it(), props.where, [it()]) });
  const need = (): string | undefined => {
    const k = paneNeed(it());
    return k ? say(k) : undefined;
  };
  return (
    <PaneView
      part={props.where === 'home' ? 'split.panes.pane' : 'panel.pane'}
      name={it().title}
      need={need()}
      open={props.open}
      allow={need() ? { label: say('stuff.pane.allow'), onClick: (a) => void pins.allow(key(), it(), taskRow(), a) } : undefined}
      reload={{ label: say('stuff.pane.reload'), onClick: () => (frame ? frame.reload() : void refetch()) }}
      unpin={{ label: say('stuff.pane.unpin'), onClick: () => void pins.unpin(it(), props.where, [it()]) }}
      back={props.onBack ? { label: say('stuff.pane.back'), onClick: props.onBack } : undefined}
    >
      <Show when={!launched.error} fallback={<PaneOff tone="warn" text={launched.error instanceof Error ? launched.error.message : say('stuff.pane.notStarted')} />}>
        <Show when={url()} fallback={<PaneOff text={say('stuff.pane.starting', { name: it().title })} />}>
          {(u) => (
            <Show when={here && origin()} fallback={<PaneOff text={say('stuff.pane.runsAt', { url: u() })} />}>
              {(o) => (
                <AppFrame
                  title={it().title}
                  src={u()}
                  origin={o()}
                  lock={paneFrameCsp([o()])}
                  sandbox="allow-scripts allow-forms allow-same-origin"
                  allow="clipboard-write"
                  loadingLabel={say('stuff.pane.starting', { name: it().title })}
                  controller={(x) => {
                    frame = x;
                    bridge.controller(x);
                  }}
                  onMessage={bridge.onMessage}
                />
              )}
            </Show>
          )}
        </Show>
      </Show>
    </PaneView>
  );
}
