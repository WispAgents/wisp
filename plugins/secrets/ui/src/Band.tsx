// A task's secret requests (ADR-0190, mock B), one line each. Waiting ones sit in the reply box over its text
// (`shell.task:composer-top`, beside the queued follow-ups), where they stay in view however long the task is: the
// lock, "Asks for NAME" (the reason on hover), Decline and Answer…, which opens the dialog. Answered ones are the band
// over the turns (`shell.task:band`): the name and Provided / Declined / Ended, so what the agent was given stays
// visible without any value.

import { For, Show, type JSX } from 'solid-js';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Box, Button, Icon, Inline, Pill, Stack, Text } from '@wisp/ui';
import { decline } from './commands.ts';
import { t } from './i18n.ts';
import { splitTask, useRequests } from './requests.ts';
import type { Request } from './types.ts';
import { VIEW } from './views.ts';

const DONE_TONE = { provided: 'good', declined: 'neutral', gone: 'warn', waiting: 'accent' } as const;

function Requests(props: ExtensionProps & { readonly waiting: boolean }): JSX.Element {
  const c = props.client;
  const where = (): { peer: string; task: string } => splitTask(c.home, props.session?.()?.id ?? '');
  const all = useRequests(c, () => where().peer, () => where().task);
  const requests = (): Request[] => all().filter((r) => (r.state === 'waiting') === props.waiting);
  const answer = (r: Request): void =>
    c.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: VIEW.answer as never, params: { peer: where().peer, id: r.id, name: r.name, reason: r.reason } } });
  const no = (r: Request): void => void c.run(decline, { peer: where().peer as never, id: r.id }).catch(() => {});
  return (
    <Show when={requests().length > 0}>
      <Box as="section" part={props.waiting ? 'secrets.waiting' : 'secrets.band'} pad="2" radius="md" border="line" surface="surface" aria-label={t('secrets.band')}>
        <Stack gap="1">
          <For each={requests()}>
            {(r) => (
              <Inline gap="2" align="center" part="secrets.request">
                <Icon name="lock" size="sm" />
                <Box grow>
                  <Text size="sm" truncate title={r.reason}>
                    <Show when={r.state === 'waiting'} fallback={<Text as="span" size="sm" mono weight="medium">{r.name}</Text>}>
                      {t('secrets.band.asks')} <Text as="span" size="sm" mono weight="semibold">{r.name}</Text>
                    </Show>
                  </Text>
                </Box>
                <Show
                  when={r.state === 'waiting'}
                  fallback={
                    <Pill tone={DONE_TONE[r.state]} size="sm" {...(r.state === 'provided' && { icon: 'check' as const })} {...(r.item && { title: r.item })}>
                      {t(`secrets.request.${r.state}` as never)}
                    </Pill>
                  }
                >
                  <Button part="secrets.decline" size="xs" variant="ghost" onClick={() => no(r)}>
                    {t('secrets.band.decline')}
                  </Button>
                  <Button part="secrets.answer" size="xs" variant="primary" haspopup="dialog" onClick={() => answer(r)}>
                    {t('secrets.band.answer')}
                  </Button>
                </Show>
              </Inline>
            )}
          </For>
        </Stack>
      </Box>
    </Show>
  );
}

/** Over the turns: the requests already answered. */
export default function Band(props: ExtensionProps): JSX.Element {
  return <Requests {...props} waiting={false} />;
}

/** In the reply box: the requests waiting on the user. */
export function Waiting(props: ExtensionProps): JSX.Element {
  return <Requests {...props} waiting />;
}
