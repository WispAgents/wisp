// Get wisp on your phone (ADR-0169; the owner's pick C, 2026-12-05): one row per phone, one button each. Both ask for
// early access: for Android wisp's grid adds the address to the Play testers and emails the link; for the iPhone it
// emails the TestFlight public link (ADR-0174). The link shows here too, as a button and a QR code. The address is shown, not asked, when wisp knows it (the one
// last used, else the signed-in grid account's); Change turns it into a field. Opened from Home's card and Settings →
// General's Phone app row. What was asked lands on Settings → Cloud's row, so each row says where you are.
import { createResource, createSignal, For, Match, Show, Switch, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { Button, Field, Inline, Input, Link, Pill, QrCode, SettingsGroup, SettingsRow, Skeleton, Stack, Text } from '@wisp/ui';
import { joinPhoneApp, phoneApp } from '../commands.ts';
import { t } from '../i18n.ts';
import { iosState, isEmail, onPhone, order, phoneOf, startEmail, type Platform } from '../phone.ts';
import { useCloud } from './state.ts';
import '../i18n/lazy.ts';

const PRIVACY = 'https://trywisp.dev/privacy.html#the-phone-app-waitlist';

export default function PhoneAppView(props: { readonly client: PluginClient; readonly params: unknown }): JSX.Element {
  const { c, peer, r } = useCloud(props.client);
  const kept = () => phoneOf(r());
  // the address to offer: what's kept shows at once; the account's comes from the grid
  const [offer] = createResource(() => c.run(phoneApp, { peer }).catch(() => undefined));
  const [typed, setTyped] = createSignal<string>();
  const [editing, setEditing] = createSignal(false);
  const [busy, setBusy] = createSignal<Platform>();
  const [problem, setProblem] = createSignal('');
  const known = (): string => startEmail({ ...kept(), suggested: offer()?.suggested ?? '' });
  const email = (): string => typed() ?? known();
  const asField = (): boolean => editing() || (!known() && !offer.loading);
  const shown = (): string => kept().email || email();

  const join = (p: Platform): void => {
    const e = email().trim();
    if (!isEmail(e)) {
      setEditing(true);
      return void setProblem(t('grid-client.phoneApp.badEmail'));
    }
    setProblem('');
    setBusy(p);
    c.run(joinPhoneApp, { peer, email: e, platform: p })
      .then(() => {
        setEditing(false);
        setTyped(undefined);
      })
      .catch((err: unknown) => setProblem(err instanceof Error ? err.message : String(err)))
      .finally(() => setBusy(undefined));
  };

  const ios = (): JSX.Element => (
    <SettingsRow
      part="grid-client.phoneApp.ios"
      tile="apple"
      title={t('grid-client.phoneApp.ios')}
      description={
        <Switch fallback={t('grid-client.phoneApp.iosOpen')}>
          <Match when={iosState(kept()) === 'added'}>{t('grid-client.phoneApp.iosInBody', { email: shown() })}</Match>
          <Match when={iosState(kept()) === 'requested'}>{t('grid-client.phoneApp.iosRequestedBody', { email: shown() })}</Match>
        </Switch>
      }
      control={
        <Switch
          fallback={
            <Button size="sm" variant="primary" loading={busy() === 'ios'} disabled={busy() !== undefined} onClick={() => join('ios')}>
              {t('grid-client.phoneApp.iosJoin')}
            </Button>
          }
        >
          <Match when={iosState(kept()) === 'added'}>
            <Pill tone="good" icon="check">
              {t('grid-client.phoneApp.iosIn')}
            </Pill>
          </Match>
          <Match when={iosState(kept()) === 'requested'}>
            <Pill tone="accent">{t('grid-client.phoneApp.iosRequested')}</Pill>
          </Match>
        </Switch>
      }
      keepRight
      below={
        <Show when={iosState(kept()) === 'added' && kept().iosLink}>
          <Stack gap="3" align="start" part="grid-client.phoneApp.iosLink">
            <Show when={kept().iosQr.length > 0}>
              <QrCode rows={kept().iosQr} label={t('grid-client.phoneApp.iosQr')} />
            </Show>
            <Button size="sm" variant="primary" icon="external" onClick={() => window.open(kept().iosLink, '_blank', 'noopener')}>
              {t('grid-client.phoneApp.iosGo')}
            </Button>
            <Text size="xs" tone="faint">
              {t('grid-client.phoneApp.iosWait')}
            </Text>
          </Stack>
        </Show>
      }
    />
  );

  const android = (): JSX.Element => (
    <SettingsRow
      part="grid-client.phoneApp.android"
      tile="android"
      title={t('grid-client.phoneApp.android')}
      description={
        <Switch fallback={t('grid-client.phoneApp.androidOpen')}>
          <Match when={kept().android === 'added'}>{t('grid-client.phoneApp.androidInBody', { email: shown() })}</Match>
          <Match when={kept().android === 'requested'}>{t('grid-client.phoneApp.androidRequestedBody', { email: shown() })}</Match>
        </Switch>
      }
      control={
        <Switch
          fallback={
            <Button size="sm" variant="primary" loading={busy() === 'android'} disabled={busy() !== undefined} onClick={() => join('android')}>
              {t('grid-client.phoneApp.androidJoin')}
            </Button>
          }
        >
          <Match when={kept().android === 'added'}>
            <Pill tone="good" icon="check">
              {t('grid-client.phoneApp.androidIn')}
            </Pill>
          </Match>
          <Match when={kept().android === 'requested'}>
            <Pill tone="accent">{t('grid-client.phoneApp.androidRequested')}</Pill>
          </Match>
        </Switch>
      }
      keepRight
      below={
        <Show when={kept().android === 'added' && kept().link}>
          <Stack gap="3" align="start" part="grid-client.phoneApp.link">
            <Show when={kept().qr.length > 0}>
              <QrCode rows={kept().qr} label={t('grid-client.phoneApp.qr')} />
            </Show>
            <Button size="sm" variant="primary" icon="external" onClick={() => window.open(kept().link, '_blank', 'noopener')}>
              {t('grid-client.phoneApp.open')}
            </Button>
            <Text size="xs" tone="faint">
              {t('grid-client.phoneApp.wait')}
            </Text>
          </Stack>
        </Show>
      }
    />
  );

  return (
    <Stack gap="4" part="grid-client.phoneApp">
      <Text tone="muted">{t('grid-client.phoneApp.lede')}</Text>
      <Switch>
        <Match when={offer.loading && !known()}>
          <Skeleton part="grid-client.phoneApp.loading" />
        </Match>
        <Match when={asField()}>
          <Field label={t('grid-client.phoneApp.email')} hint={t('grid-client.phoneApp.emailHint')} {...(problem() ? { error: problem() } : {})}>
            <Input
              type="email"
              inputMode="email"
              autocomplete="email"
              placeholder="you@example.com"
              maxLength={254}
              value={email()}
              autofocus
              onInput={(v) => {
                setTyped(v);
                setProblem('');
              }}
            />
          </Field>
        </Match>
        <Match when={true}>
          <Stack gap="1">
            <Inline gap="2">
              <Text size="sm" tone="muted">
                {t('grid-client.phoneApp.as', { email: email() })}
              </Text>
              <Button size="sm" variant="link" onClick={() => setEditing(true)}>
                {t('grid-client.phoneApp.change')}
              </Button>
            </Inline>
            <Show when={problem()}>
              <Text size="xs" tone="bad">
                {problem()}
              </Text>
            </Show>
          </Stack>
        </Match>
      </Switch>
      <SettingsGroup part="grid-client.phoneApp.rows">
        <For each={order(onPhone(navigator.userAgent))}>{(p) => (p === 'ios' ? ios() : android())}</For>
      </SettingsGroup>
      <Text size="xs" tone="faint">
        {t('grid-client.phoneApp.privacy')} <Link href={PRIVACY}>{t('grid-client.phoneApp.privacyLink')}</Link>
      </Text>
    </Stack>
  );
}
