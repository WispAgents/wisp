// The corner card that follows the task: its title, how it stands and what it's doing, Open in wisp, and a reload of the page
// once it's done. It keeps its height whatever it says. One long poll open at a time.

import { Show, createSignal, onCleanup, onMount, type JSX } from 'solid-js';
import type { client } from '../api.ts';
import { ext } from '../chrome.ts';
import { t } from '../i18n.ts';
import { AtWork, Button, Icon, IconButton } from '../ui.tsx';
import type { FrameMsg, TaskCard, ToWorker } from '../wire.ts';
import { Mark } from './lists.tsx';
import { ended, statusOf } from './model.ts';

/** A task just started, and what the agents are called. */
export interface Sent {
  readonly id: string;
  readonly names: ReadonlyMap<string, string>;
}

const chrome = ext();
const frame = (f: FrameMsg): Promise<unknown> => chrome.runtime.sendMessage({ t: 'frame', frame: f } satisfies ToWorker);

export function CardView(props: { readonly sent: Sent; readonly base: string; readonly api: ReturnType<typeof client> }): JSX.Element {
  const [card, setCard] = createSignal<TaskCard | undefined>();
  const [lost, setLost] = createSignal(false);
  const [reload, setReload] = createSignal(false);
  const stop = new AbortController();
  onCleanup(() => stop.abort());
  onMount(() => {
    void (async () => {
      let after: string | undefined;
      let misses = 0;
      while (!stop.signal.aborted) {
        try {
          const c = await props.api.task(props.sent.id, after, stop.signal);
          misses = 0;
          after = c.key;
          setCard(c);
          if (ended(c)) {
            if (reload()) void frame({ t: 'reload' });
            return;
          }
        } catch {
          if (stop.signal.aborted) return;
          misses += 1;
          if (misses > 5) return void setLost(true);
          await new Promise((r) => setTimeout(r, 2000 * misses));
        }
      }
    })();
  });
  const status = (): ReturnType<typeof statusOf> => statusOf(card());
  const doing = (): string => (lost() ? t('card.lost') : (card()?.doing ?? ''));
  const over = (): boolean => ((c) => c !== undefined && ended(c))(card());
  return (
    <div data-ui="card">
      <div data-ui="top">
        <span data-ui="state" data-tone={status().tone}>
          <Show when={status().tone !== 'run'} fallback={<Show when={!lost()} fallback={<i />}>{<AtWork />}</Show>}>
            <Show when={status().tone !== 'ask'} fallback={<i />}>
              <Icon name={status().tone === 'fin' ? 'check' : 'x'} />
            </Show>
          </Show>
        </span>
        <span data-ui="cut" data-strong="" title={card()?.title}>
          {card()?.title ?? t('card.starting')}
        </span>
        <span data-ui="grow" />
        <IconButton name="x" small label={t('card.close')} onPress={() => void frame({ t: 'close' })} />
      </div>
      <div data-ui="doing" aria-live="polite">
        <Show when={!lost() && card()}>
          <span data-word={status().tone}>{status().label}</span>
        </Show>
        <span data-ui="cut" data-tone="mut" title={doing()}>
          {doing()}
        </span>
      </div>
      <div data-ui="by">
        <Show when={card()}>
          {(c) => (
            <>
              <Mark agent={c().agent} />
              <span data-ui="cut">{props.sent.names.get(c().agent) ?? c().agent}</span>
              <Show when={c().project}>
                <Icon name="folder" />
                <span data-ui="cut">{c().project}</span>
              </Show>
            </>
          )}
        </Show>
      </div>
      <div data-ui="do">
        <Button main onPress={() => void chrome.tabs.create({ url: `${props.base}/task/${encodeURIComponent(props.sent.id)}` })}>
          {t('card.open')}
        </Button>
        <Show when={!over() && !lost()}>
          <button type="button" data-ui="toggle" role="checkbox" aria-checked={reload()} onClick={() => setReload(!reload())}>
            <span data-ui="tick">
              <Icon name="check" />
            </span>
            {t('card.reload')}
          </button>
        </Show>
      </div>
    </div>
  );
}
