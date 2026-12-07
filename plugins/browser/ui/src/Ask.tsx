// A browser asks to start tasks (ADR-0191 §2): a card at the top of the task list with the code Chrome shows, Allow
// and Deny, until it's answered or its 10 minutes are up. Nothing while none asks.
import { createSignal, For, onCleanup, type JSX } from 'solid-js';
import type { ExtensionProps } from '@wisp/shell';
import { Button, Callout, Inline, useSignal } from '@wisp/ui';
import { t } from './i18n.ts';
import './i18n/lazy.ts';
import { allow, asking, deny, KIND, TOPIC, type PairRow } from './types.ts';

export default function Ask(props: ExtensionProps): JSX.Element {
  const c = props.client;
  const peer = c.home;
  const scope = c.scope.child('browser-ask');
  onCleanup(() => scope.dispose());
  c.watch(peer, TOPIC, scope, { passive: true });
  const rows = useSignal(c.entities.list<PairRow>(KIND));
  // a request's 10 minutes run out with nothing written: look again each half minute
  const [now, setNow] = createSignal(scope.timers.now());
  scope.interval(30_000, () => setNow(scope.timers.now()));
  const [busy, setBusy] = createSignal<string>();
  const answer = (id: string, yes: boolean): void => {
    setBusy(id);
    void (yes ? c.run(allow, { peer, id }) : c.run(deny, { peer, id }))
      .catch(() => undefined)
      .finally(() => setBusy(undefined));
  };
  return (
    <For each={asking(rows() as readonly PairRow[], now())}>
      {(r) => (
        <Callout
          part="browser.ask"
          tone="accent"
          icon="web"
          title={t('browser.ask.title', { name: r.name })}
          action={
            <Inline gap="1">
              <Button size="sm" variant="primary" loading={busy() === r.id} onClick={() => answer(r.id, true)}>
                {t('browser.ask.allow')}
              </Button>
              <Button size="sm" variant="ghost" disabled={busy() === r.id} onClick={() => answer(r.id, false)}>
                {t('browser.ask.deny')}
              </Button>
            </Inline>
          }
        >
          {t('browser.ask.body', { code: r.code })}
        </Callout>
      )}
    </For>
  );
}
