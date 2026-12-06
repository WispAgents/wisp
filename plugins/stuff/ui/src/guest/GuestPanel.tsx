// A task's live guest link (ADR-0181, the owner's pick B): what the ⋯ menu's Share with guest… opens and what the
// head's Guest · live button pops. No link: what a guest sees and Share live link (or what's missing first: the switch,
// a grid sign-in, this computer on the grid). A live link: its URL, Copy link, New link, Stop sharing, opened or not
// and when it ends. Share and New link wait for the URL, busy in place; Stop sharing drops it at once.
import type { EntityKey, PluginClient } from '@wisp/client';
import { Button, Callout, Inline, Input, Pill, Stack, Text, useSignal } from '@wisp/ui';
import { createSignal, Show, type JSX } from 'solid-js';
import { copyText } from '../share/clipboard.ts';
import { guestMake, guestOf, guestStop } from './commands.ts';
import { hoursLeft, liveLink, slotOf, type GuestShared } from './model.ts';
import '../i18n/lazy.ts';

export function GuestPanel(props: { readonly client: PluginClient; readonly session: EntityKey; readonly onDone?: () => void }): JSX.Element {
  const c = props.client;
  const t = (k: string, v?: Readonly<Record<string, string | number>>): string => c.t(k, v);
  const row = useSignal(c.entities.row<unknown>('session', props.session));
  // the URL is the owner's alone (secrets.json): read once; the slot says, live, whether the link still works
  const [shared, setShared] = createSignal<GuestShared | null>(null);
  const [needs, setNeeds] = createSignal('');
  const [read, setRead] = createSignal(false);
  const [busy, setBusy] = createSignal<'' | 'make' | 'stop'>('');
  const [failed, setFailed] = createSignal('');
  const [copied, setCopied] = createSignal(false);
  c.run(guestOf, { session: props.session }).then(
    (o) => {
      setShared(o.link ?? null);
      setNeeds(o.needs);
      setRead(true);
    },
    (err: unknown) => {
      setFailed(err instanceof Error ? err.message : String(err));
      setRead(true);
    },
  );
  const now = (): number => Date.now();
  // a link ended elsewhere (Stop on another device, the task archived, its day passed) leaves the panel at once; a link
  // just made shows before the task's patch names it
  const link = (): GuestShared | null => {
    const s = shared();
    if (!s || now() >= s.expiresAt) return null;
    const slot = slotOf(row());
    return slot.link?.id === s.id && !liveLink(slot, now()) ? null : s;
  };
  const opened = (): boolean => !!(liveLink(slotOf(row()), now())?.openedAt ?? link()?.openedAt);
  const copy = (url: string): void => {
    void copyText(url).then((ok) => {
      if (!ok) return;
      setCopied(true);
      c.scope.timeout(2200, () => setCopied(false));
    });
  };
  const make = (): void => {
    setBusy('make');
    setFailed('');
    c.run(guestMake, { session: props.session })
      .then((s) => {
        setShared(s);
        copy(s.url);
      })
      .catch((err: unknown) => setFailed(err instanceof Error ? err.message : String(err)))
      .finally(() => setBusy(''));
  };
  const stop = (): void => {
    const was = shared();
    setShared(null);
    setBusy('stop');
    c.run(guestStop, { session: props.session })
      .then(() => props.onDone?.())
      .catch(() => setShared(was))
      .finally(() => setBusy(''));
  };
  return (
    <Stack part="guest.panel" gap="3">
      <Show
        when={link()}
        fallback={
          <>
            <Text part="guest.what" tone="muted" size="sm">
              {t('stuff.guest.what')}
            </Text>
            <Show when={needs()}>{(n) => <Callout tone="info">{n()}</Callout>}</Show>
            <Show when={failed()}>{(f) => <Callout tone="bad">{f()}</Callout>}</Show>
            <Inline part="guest.foot" justify="end" gap="2">
              <Button part="guest.make" variant="primary" size="sm" icon="web" loading={busy() === 'make'} disabled={!read() || !!needs()} onClick={make}>
                {t('stuff.guest.make')}
              </Button>
            </Inline>
          </>
        }
      >
        {(l) => (
          <>
            <Inline part="guest.state" gap="2">
              <Pill tone={opened() ? 'good' : 'neutral'} dot size="sm">
                {opened() ? t('stuff.guest.opened') : t('stuff.guest.notOpened')}
              </Pill>
              <Text tone="muted" size="sm" truncate>
                {t('stuff.guest.ends', { n: hoursLeft(l().expiresAt, now()) })}
              </Text>
            </Inline>
            <Input part="guest.url" aria-label={t('stuff.guest.link')} value={l().url} readOnly mono />
            <Text part="guest.note" tone="muted" size="sm">
              {t('stuff.guest.note')}
            </Text>
            <Show when={failed()}>{(f) => <Callout tone="bad">{f()}</Callout>}</Show>
            <Inline part="guest.foot" gap="2">
              <Button part="guest.copy" variant="primary" size="sm" icon={copied() ? 'check' : 'copy'} onClick={() => copy(l().url)}>
                {copied() ? t('stuff.guest.copied') : t('stuff.guest.copy')}
              </Button>
              <Button part="guest.new" size="sm" icon="replay" loading={busy() === 'make'} onClick={make}>
                {t('stuff.guest.new')}
              </Button>
              <Inline part="guest.gap" grow />
              <Button part="guest.stop" variant="ghost" tone="bad" size="sm" icon="stop" loading={busy() === 'stop'} onClick={stop}>
                {t('stuff.guest.stop')}
              </Button>
            </Inline>
          </>
        )}
      </Show>
    </Stack>
  );
}
