// A factory run's history (ADR-0202; the History tab of mock B, design/mockups/workflow-debug.html), from the band's
// menu: `factory.why`'s summary (how it ended, each loop back and why) and its rounds, one line per station's turn,
// the same lines `wisp factory why` prints and an agent reads with `factory_why`.
import { For, Show, createResource, type JSX } from 'solid-js';
import { defineCommand, type EntityKey, type PluginClient } from '@wisp/client';
import { Dialog, Skeleton, Stack, Text } from '@wisp/ui';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

/** `factory.why`'s answer (plugins/factory/host: the run's summary and its rounds' lines). */
export interface FactoryWhy {
  readonly summary?: readonly string[];
  readonly rounds?: readonly { readonly round: number; readonly lines: readonly string[] }[];
}

const why = defineCommand<{ session: EntityKey }, FactoryWhy>({
  id: 'factory.why',
  owner: (a) => a.session,
  wire: (a) => ({ id: a.session.slice(a.session.indexOf(':') + 1) }),
  optimistic: 'none',
  pending: 'the factory run’s history',
});

export default function History(props: { readonly client: PluginClient; readonly session: EntityKey; readonly onClose: () => void }): JSX.Element {
  const [read] = createResource(() => props.client.run(why, { session: props.session }).catch(() => undefined));
  return (
    <Dialog open size="md" title={t('wisp.factory.history')} onOpenChange={(o) => !o && props.onClose()} part="factory.history">
      <Show
        when={read()}
        fallback={
          <Stack gap="2">
            <Skeleton />
            <Skeleton />
            <Skeleton width="2/3" />
          </Stack>
        }
      >
        {(w) => (
          <Stack gap="4">
            <Stack gap="1">
              <For each={w().summary ?? []}>
                {(l) => (
                  <Text part="factory.history.summary" size="sm">
                    {l}
                  </Text>
                )}
              </For>
            </Stack>
            <For each={w().rounds ?? []}>
              {(r) => (
                <Stack gap="1" part="factory.history.round">
                  <Text size="sm" weight="medium">
                    {t('wisp.factory.round', { round: r.round })}
                  </Text>
                  <For each={r.lines}>
                    {(l) => (
                      <Text size="sm" tone="muted" lines={2} title={l}>
                        {l}
                      </Text>
                    )}
                  </For>
                </Stack>
              )}
            </For>
          </Stack>
        )}
      </Show>
    </Dialog>
  );
}
