// `wisp.stuff.guestDock` (ADR-0181, the owner's pick B): a guest's messages wait above the reply box
// (`shell.task:foot`), one line each: a Guest pill, the text, Send and Dismiss. Send runs it as the owner's follow-up
// (queued behind a running turn), Dismiss drops it; either leaves the dock at once and comes back with the refusal's
// toast. On a phone the same rows sit in one card.
import type { EntityKey } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Button, Card, Inline, Pill, Stack, Text } from '@wisp/ui';
import { createSignal, For, Show, type JSX } from 'solid-js';
import { requestDismiss, requestSend } from './commands.ts';
import { slotOf, waiting, type GuestRequest } from './model.ts';
import '../i18n/lazy.ts';

export default function GuestDock(props: ExtensionProps): JSX.Element {
  const c = props.client;
  const key = (): EntityKey | undefined => (props.id ?? props.session?.()?.id) as EntityKey | undefined;
  // decided here, before the task's patch says so
  const [decided, setDecided] = createSignal<ReadonlySet<string>>(new Set());
  const rows = (): readonly GuestRequest[] => waiting(slotOf(props.session?.()), decided());
  const decide = (r: GuestRequest, send: boolean): void => {
    const k = key();
    if (!k) return;
    setDecided((d) => new Set([...d, r.id]));
    const back = (): void => {
      setDecided((d) => new Set([...d].filter((x) => x !== r.id)));
    };
    (send ? c.run(requestSend, { session: k, id: r.id }) : c.run(requestDismiss, { session: k, id: r.id })).catch(back);
  };
  return (
    <Show when={rows().length > 0}>
      <Card part="guest.dock" pad="2">
        <Stack gap="1">
          <For each={rows()}>
            {(r) => (
              // Send and Dismiss always show (a touch screen has no hover; a row's own actions only show on one)
              <Inline part="guest.request" gap="2">
                <Pill tone="accent" size="sm">
                  {c.t('stuff.guest.pill')}
                </Pill>
                <Inline grow>
                  <Text truncate title={r.text}>
                    {r.text}
                  </Text>
                </Inline>
                <Button part="guest.send" variant="primary" size="sm" icon="send" onClick={() => decide(r, true)}>
                  {c.t('stuff.guest.send')}
                </Button>
                <Button part="guest.dismiss" size="sm" onClick={() => decide(r, false)}>
                  {c.t('stuff.guest.dismiss')}
                </Button>
              </Inline>
            )}
          </For>
        </Stack>
      </Card>
    </Show>
  );
}
