// The toolbar popup (ADR-0186 §1): Point, Area, Page on this tab; whether this browser is connected to wisp (and the
// code wisp shows while it asks); wisp's address. Built from the kit, like the composer.

import { Show, createResource, createSignal, onCleanup, onMount, type JSX } from 'solid-js';
import { Button, Callout, Divider, Field, Grid, Inline, Input, OneTimeCode, Stack, Text } from '@wisp/ui';
import { DEFAULT_WISP, wispAddress } from '../api.ts';
import { ext } from '../chrome.ts';
import { t } from '../i18n.ts';
import type { PairView, PickMode, ToWorker } from '../wire.ts';

const chrome = ext();
const send = <T,>(m: ToWorker): Promise<T> => chrome.runtime.sendMessage<T>(m);

/** Pages Chrome keeps extensions out of (chrome://, the Web Store, the new tab page). */
const pickable = (url: string | undefined): boolean => url === undefined || /^(https?|file):/.test(url);

export function Popup(): JSX.Element {
  const [pair, setPair] = createSignal<PairView>({ state: 'none' });
  const [wisp, setWisp] = createSignal(DEFAULT_WISP);
  const [typed, setTyped] = createSignal('');
  const [bad, setBad] = createSignal(false);
  const [tab] = createResource(async () => (await chrome.tabs.query({ active: true, currentWindow: true }))[0]);

  const load = async (): Promise<void> => {
    const v = await chrome.storage.local.get(['pair', 'wisp', 'key', 'pairId']);
    const p = (v['pair'] as PairView | undefined) ?? { state: 'none' };
    setPair(typeof v['key'] === 'string' && p.state !== 'asking' ? { state: 'paired', id: typeof v['pairId'] === 'string' ? v['pairId'] : '' } : p);
    const w = typeof v['wisp'] === 'string' && v['wisp'] ? v['wisp'] : DEFAULT_WISP;
    setWisp(w);
    setTyped(w);
    // a request the worker stopped waiting on (Chrome stops idle workers): wait on it again
    if (p.state === 'asking') void send({ t: 'pair', resume: true });
  };
  const onChange = (): void => void load();
  onMount(() => {
    void load();
    chrome.storage.onChanged.addListener(onChange);
  });
  onCleanup(() => chrome.storage.onChanged.removeListener(onChange));

  const point = (mode: PickMode): void => {
    void send({ t: 'point', mode }).then(() => window.close());
  };

  const save = async (): Promise<void> => {
    const a = wispAddress(typed());
    if (!a) return void setBad(true);
    setBad(false);
    // another computer than this one: Chrome asks before the extension may reach it
    if (!/^http:\/\/(127\.0\.0\.1|localhost)(:\d+)?$/.test(a) && !(await chrome.permissions.request({ origins: [`${a}/*`] }))) return;
    if (a !== wisp()) {
      await chrome.storage.local.remove(['key', 'pairId']);
      await chrome.storage.local.set({ wisp: a, pair: { state: 'none' } });
    }
  };

  return (
    <Stack gap="3" pad="4" part="chrome.popup">
      <Show when={pickable(tab()?.url)} fallback={<Callout tone="info">{t('popup.cantHere')}</Callout>}>
        <Grid columns={3} gap="2">
          <Button variant="primary" icon="target" fill onClick={() => point('point')} title={t('popup.pointHint')} disabled={pair().state !== 'paired'}>
            {t('popup.point')}
          </Button>
          <Button variant="secondary" icon="expand" fill onClick={() => point('area')} title={t('popup.areaHint')} disabled={pair().state !== 'paired'}>
            {t('popup.area')}
          </Button>
          <Button variant="secondary" icon="file" fill onClick={() => point('page')} title={t('popup.pageHint')} disabled={pair().state !== 'paired'}>
            {t('popup.page')}
          </Button>
        </Grid>
      </Show>
      <Divider />
      <Show when={pair().state === 'paired'}>
        <Inline gap="2" justify="between">
          <Text size="sm" weight="semibold">
            {t('popup.paired')}
          </Text>
          <Inline gap="1">
            <Button size="sm" variant="ghost" onClick={() => void chrome.tabs.create({ url: wisp() })}>
              {t('popup.openWisp')}
            </Button>
            <Button size="sm" variant="ghost" onClick={() => void send({ t: 'unpair' })}>
              {t('popup.disconnect')}
            </Button>
          </Inline>
        </Inline>
      </Show>
      <Show when={pair().state === 'none' || pair().state === 'refused'}>
        <Stack gap="2">
          <Show when={pair().state === 'refused' && (pair() as { why: string }).why}>{(why) => <Callout tone="warn" title={t('popup.refused')}>{why()}</Callout>}</Show>
          <Text size="sm" tone="muted">
            {t('popup.connectWhy')}
          </Text>
          <Button variant="primary" onClick={() => void send({ t: 'pair' })}>
            {pair().state === 'refused' ? t('popup.tryAgain') : t('popup.connect')}
          </Button>
          <Text size="xs" tone="muted">
            {t('popup.off')}
          </Text>
        </Stack>
      </Show>
      <Show when={pair().state === 'asking' ? (pair() as { code: string }) : undefined}>
        {(p) => (
          <Stack gap="2">
            <Text size="sm" weight="semibold">
              {t('popup.asking')}
            </Text>
            <OneTimeCode code={p().code} />
            <Text size="sm" tone="muted">
              {t('popup.askingCode', { code: p().code })}
            </Text>
            <Inline gap="2">
              <Button size="sm" variant="secondary" onClick={() => void chrome.tabs.create({ url: wisp() })}>
                {t('popup.openWisp')}
              </Button>
              <Button size="sm" variant="ghost" onClick={() => void chrome.storage.local.set({ pair: { state: 'none' } })}>
                {t('popup.cancel')}
              </Button>
            </Inline>
          </Stack>
        )}
      </Show>
      <Divider />
      <Field label={t('popup.address')} {...(bad() && { error: t('popup.badAddress') })}>
        <Inline gap="2">
          <Input size="sm" mono value={typed()} onInput={setTyped} onKeyDown={(e) => e.key === 'Enter' && void save()} autocapitalize="off" spellcheck={false} />
          <Show when={typed() !== wisp()}>
            <Button size="sm" variant="secondary" onClick={() => void save()}>
              {t('popup.save')}
            </Button>
          </Show>
        </Inline>
      </Field>
    </Stack>
  );
}
