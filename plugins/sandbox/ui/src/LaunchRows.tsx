// The `/sandbox` launches on top of the task list (`shell.list:top`, the owner's 2026-11-25 report): each as a task
// row from the first frame, its mark a tiny box building itself while the sandbox comes up (kit BuildBoxMark, the
// launch page's box at icon size; amber waiting on you, cracked once it failed), then gone when its task's own
// row is there; one waiting for Claude's sign-in asks for it, one that failed says why until it's dismissed. A press
// opens its page; a right-click (a long-press on a phone) offers Cancel while it comes up (the owner's 2026-12-07
// report: the server stops it and deletes the sandbox it made), Try again and Dismiss once it failed.
import { For, createSignal, type JSX } from 'solid-js';
import type { PeerId } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { BuildBoxMark, ContextMenu, FeedItem, IconButton, ListRow, Pill, Stack, Time, useSignal, type MenuEntry } from '@wisp/ui';
import { dismiss, retry } from './commands.ts';
import { t } from './i18n.ts';
import { LAUNCH, shown, type LaunchRow } from './launches.ts';
import { LAUNCHING } from './views.ts';
import './i18n/lazy.ts';

const say = t as (k: string, v?: Readonly<Record<string, string | number>>) => string;

export function subOf(r: LaunchRow): string {
  if (r.state === 'signin') return t('sandbox.row.signin');
  if (r.state === 'failed') return say('sandbox.row.failed', { why: r.error ?? '' });
  return t('sandbox.row.preparing');
}

/** A launch's right-click menu: Cancel while it comes up or waits for the sign-in; Try again and Dismiss once it failed. */
export function menuOf(r: LaunchRow | undefined): MenuEntry[] {
  if (!r) return [];
  if (r.state === 'failed') {
    return [
      { value: 'retry', label: t('sandbox.retry'), icon: 'rotate' },
      { value: 'dismiss', label: t('sandbox.dismiss'), icon: 'x' },
    ];
  }
  return [{ value: 'cancel', label: t('sandbox.cancel'), icon: 'x', danger: true }];
}

export default function LaunchRows(props: ExtensionProps): JSX.Element {
  const c = props.client;
  const all = useSignal(c.entities.list<LaunchRow>(LAUNCH));
  const rows = (): LaunchRow[] => shown(all() as readonly LaunchRow[]);
  // the row the menu is for: set by its right-click before the menu opens (the task list's own way)
  const [menuFor, setMenuFor] = createSignal<LaunchRow>();
  const pick = (v: string): void => {
    const r = menuFor();
    if (!r) return;
    const peer = c.home as PeerId;
    if (v === 'retry') void c.run(retry, { peer, id: r.id });
    else void c.run(dismiss, { peer, id: r.id });
  };
  return (
    <ContextMenu items={menuOf(menuFor())} onSelect={pick} part="sandbox.launch.menu">
      <Stack gap="0" part="sandbox.launches">
        <For each={rows()}>
          {(r) => (
            // in a FeedItem as a task's row is: its 1px border lines the title up with the tasks' below
            <FeedItem part="sandbox.launch.item" id={r.id}>
              <ListRow
                part="sandbox.launch.row"
                layout="feed"
                title={r.title}
                strong={r.state === 'signin'}
                lead={<BuildBoxMark state={r.state === 'failed' ? 'failed' : r.state === 'signin' ? 'waiting' : 'working'} part="sandbox.launch.mark" />}
                sub={subOf(r)}
                subTone={r.state === 'preparing' ? 'accent-ink' : 'warn'}
                subTitle={subOf(r)}
                pills={
                  <Pill tone="neutral" variant="outline" icon="box">
                    {t('sandbox.pill')}
                  </Pill>
                }
                time={<Time at={r.at} />}
                quick={r.state === 'preparing' ? 0 : 1}
                actions={
                  r.state === 'preparing' ? undefined : (
                    <IconButton icon="x" size="sm" variant="ghost" label={say('sandbox.row.dismiss', { name: r.title })} onClick={() => void c.run(dismiss, { peer: c.home as PeerId, id: r.id })} />
                  )
                }
                onOpen={() => c.navigate({ t: 'openView', id: LAUNCHING as never, params: { id: r.id } as never })}
                onContextMenu={() => setMenuFor(r)}
              />
            </FeedItem>
          )}
        </For>
      </Stack>
    </ContextMenu>
  );
}
