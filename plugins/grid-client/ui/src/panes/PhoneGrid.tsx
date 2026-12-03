// Machines → Add to your phone → wisp Grid (ADR-0161), in `shell.settings:phone`: the way picked first. Not signed in
// to a grid, or this computer not on it yet: the same sign-in (and Add to grid) as Settings → Machines, first. Then a
// one-time code from the grid as a QR: the phone app scans it and is signed in to the same account, with this computer
// in its list. A code lives two minutes, so a new one replaces it before then, while the pane is open.
import { createEffect, createResource, createSignal, Match, onCleanup, Switch, type JSX } from 'solid-js';
import type { ExtensionProps } from '@wisp/shell/contract';
import { Button, Callout, QrCode, Skeleton, Stack, Text } from '@wisp/ui';
import { phonePair } from '../commands.ts';
import { t } from '../i18n.ts';
import { host, useCloud } from './state.ts';
import Reach from './Reach.tsx';
import '../i18n/lazy.ts';

/** A new code this long before the shown one dies, so a scan never lands on a dead one. */
const RENEW_EARLY_MS = 15_000;

export default function PhoneGrid(props: ExtensionProps): JSX.Element {
  const { c, peer, r } = useCloud(props.client);
  const ready = (): boolean => !!r()?.signedIn && !!r()?.computer?.on;
  const [turn, setTurn] = createSignal(0);
  const [pair, { refetch }] = createResource(
    () => (ready() ? turn() + 1 : false),
    () => c.run(phonePair, { peer }),
  );
  createEffect(() => {
    const p = pair.latest;
    if (!p) return;
    const stop = c.scope.timeout(Math.max(5_000, p.expiresAt - c.scope.timers.now() - RENEW_EARLY_MS), () => setTurn((n) => n + 1));
    onCleanup(stop);
  });
  return (
    <Switch>
      <Match when={!ready()}>
        <Stack gap="2" part="grid-client.phone.first">
          <Text size="sm" tone="muted">
            {t(r()?.signedIn ? 'grid-client.phone.addFirst' : 'grid-client.phone.signInFirst')}
          </Text>
          <Reach {...props} />
        </Stack>
      </Match>
      <Match when={pair.error && !pair.latest}>
        <Callout tone="bad" part="grid-client.phone.failed" action={<Button size="sm" variant="ghost" icon="replay" onClick={() => void refetch()}>{t('grid-client.phone.again')}</Button>}>
          {pair.error instanceof Error ? pair.error.message : t('grid-client.phone.failed')}
        </Callout>
      </Match>
      <Match when={pair.latest}>
        {(p) => (
          <Stack gap="3" part="grid-client.phone.code">
            <QrCode rows={p().qr} label={t('grid-client.phone.qr', { grid: host(p().grid) })} part="grid-client.phone.qr" />
            <Text size="sm" tone="muted">
              {t('grid-client.phone.how', { grid: host(p().grid), handle: r()?.handle ?? '' })}
            </Text>
            <Text size="xs" tone="faint">
              {t('grid-client.phone.once')}
            </Text>
          </Stack>
        )}
      </Match>
      <Match when={true}>
        <Skeleton shape="block" width="1/2" label={t('grid-client.phone.making')} />
      </Match>
    </Switch>
  );
}
