// Machines → Add to your phone (ADR-0065 §2, ADR-0161): the QR the phone app's *Add computer → Scan from your computer*
// reads. One switch picks the way the phone reaches this computer: **wisp Grid** first and picked (wisp.grid-client fills
// `shell.settings:phone`: sign in first, then a one-time code that signs the phone in), then over SSH, through the
// tailnet (works away from home) or this network (`wisp+ssh://you@host?fp=SHA256:…&name=…`, the host key pinned before
// the first connect). Over SSH it says how to turn SSH on when it's off, and gives the address to type when the host
// key can't be read. Laid out as the owner's pick A (2026-12-03): the ways beside the title, then the QR and the
// numbered steps side by side (stacked on a phone-wide pane), what it signs in as or points to below.
import { createMemo, createResource, createSignal, Match, Show, Switch, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { Slot, useExtensions, useShell } from '@wisp/shell';
import { Button, Callout, Code, CopyCommand, Divider, Grid, Inline, QrCode, Skeleton, Stack, Steps, Tabs, Text, Wrap, type Step } from '@wisp/ui';
import { phoneCode, type PhoneCode, type PhonePairing } from '../commands.ts';
import { t } from '../i18n.ts';
import '../i18n/lazy.ts';

const GRID = 'grid';
const PHONE_WAYS = 'shell.settings:phone';

/** The ways the switch offers, in order: the grid when a plugin fills it, then each SSH code; the first is picked. */
export function phoneWays(grid: boolean, codes: readonly PhoneCode[]): readonly string[] {
  return [...(grid ? [GRID] : []), ...codes.map((c) => c.via)];
}

/** The SSH way's steps: on the phone, scan, then the password once. */
function sshSteps(): readonly Step[] {
  return [
    { title: t('machines.phone.1'), detail: t('machines.phone.1.text'), status: 'pending' },
    { title: t('machines.phone.2'), detail: t('machines.phone.2.text'), status: 'pending' },
    { title: t('machines.phone.3'), detail: t('machines.phone.3.text'), status: 'pending' },
  ];
}

/** An SSH way: the QR and where it points on one side, the steps on the other; the code to copy and Re-check below. */
function SshCode(props: { readonly p: PhonePairing; readonly k: PhoneCode; readonly copy: (s: string) => void; readonly recheck: () => void }): JSX.Element {
  return (
    <Stack gap="4" part="machines.phone.code">
      <Grid min="qr" gap="6" align="start">
        <Stack gap="2">
          <QrCode rows={props.k.qr} label={t('machines.phone.qr', { target: `${props.p.user}@${props.k.host}` })} part="machines.phone.qr" />
          <Text size="sm" tone="muted">
            {t(props.k.via === 'tailscale' ? 'machines.phone.via.tailscale.text' : 'machines.phone.via.lan.text')}
          </Text>
        </Stack>
        <Steps numbered items={sshSteps()} part="machines.phone.steps" />
      </Grid>
      <Divider />
      <Stack gap="2">
        <Inline gap="2" justify="between">
          <Code>{`${props.p.user}@${props.k.host}`}</Code>
          <Button size="sm" variant="ghost" icon="replay" onClick={props.recheck} part="machines.phone.recheck">
            {t('machines.recheck')}
          </Button>
        </Inline>
        <CopyCommand command={props.k.code} label={t('machines.phone.copy')} onCopy={props.copy} />
        <Text size="xs" tone="faint">
          {t('machines.phone.key', { fingerprint: props.k.fingerprint })}
        </Text>
      </Stack>
    </Stack>
  );
}

export function PhonePane(props: { readonly client: PluginClient }): JSX.Element {
  const c = props.client;
  const shell = useShell();
  const gridWays = useExtensions(PHONE_WAYS);
  const [pair, { refetch }] = createResource(() => c.run(phoneCode, { peer: c.home }).catch(() => undefined));
  const [picked, setPicked] = createSignal<string | undefined>();
  const ways = createMemo(() => phoneWays(gridWays().length > 0, pair()?.codes ?? []));
  const way = (): string | undefined => (ways().includes(picked() ?? '') ? picked() : ways()[0]);
  const code = (): PhoneCode | undefined => pair()?.codes.find((x) => x.via === way());
  const copy = (text: string): void => void shell.platform.copy(text).then((ok) => ok && shell.toast.show(t('machines.copied')));
  const recheck = (): void => void refetch();
  const label = (w: string): string => t(w === GRID ? 'machines.phone.via.grid' : w === 'tailscale' ? 'machines.phone.via.tailscale' : 'machines.phone.via.lan');
  return (
    <Stack gap="5" part="machines.phone">
      <Wrap gap="3" justify="between" align="center" part="machines.phone.head">
        <Stack gap="1">
          <Text weight="semibold">{t('machines.phone.title')}</Text>
          <Text size="sm" tone="muted">
            {t(way() === GRID ? 'machines.phone.lead.grid' : 'machines.phone.lead')}
          </Text>
        </Stack>
        <Show when={ways().length > 1}>
          <Tabs
            variant="seg"
            aria-label={t('machines.phone.via')}
            value={way() ?? ''}
            onChange={setPicked}
            items={ways().map((w) => ({ value: w, label: label(w) }))}
            part="machines.phone.via"
          />
        </Show>
      </Wrap>
      <Switch>
        <Match when={way() === GRID}>
          <Slot input={PHONE_WAYS} layout="contents" />
        </Match>
        <Match when={pair.loading && !pair()}>
          <Skeleton shape="block" width="1/2" label={t('machines.phone.looking')} />
        </Match>
        <Match when={!pair()}>
          <Callout
            tone="bad"
            part="machines.phone.failed"
            action={
              <Button size="sm" variant="ghost" icon="replay" onClick={recheck}>
                {t('machines.recheck')}
              </Button>
            }
          >
            {t('machines.phone.failed')}
          </Callout>
        </Match>
        <Match when={pair()}>
          {(p) => (
            <>
              <Show when={!p().ssh.running}>
                <Callout
                  tone="warn"
                  title={t('machines.phone.sshOff')}
                  part="machines.phone.sshOff"
                  action={
                    <Button size="sm" variant="ghost" icon="replay" onClick={recheck}>
                      {t('machines.recheck')}
                    </Button>
                  }
                >
                  {t('machines.phone.sshOff.text')}
                </Callout>
              </Show>
              <Show
                when={code()}
                fallback={
                  <Callout tone="warn" title={t('machines.phone.noKey')} part="machines.phone.noKey">
                    {t('machines.phone.noKey.text')}
                    <CopyCommand command={`${p().user}@${p().hostname}`} label={t('machines.copy')} onCopy={copy} />
                  </Callout>
                }
              >
                {(k) => <SshCode p={p()} k={k()} copy={copy} recheck={recheck} />}
              </Show>
            </>
          )}
        </Match>
      </Switch>
    </Stack>
  );
}
