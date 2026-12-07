// The toolbar popup (ADR-0189 §1), the owner's pick B (design/mockups/chrome-popup-b-*.png): the wisp mark and
// whether this browser is connected; then one big Point, Area and Whole page under it, and the shortcut; at the
// foot, wisp's address with Open wisp and Disconnect. Before it's connected: Connect (or the code wisp shows while
// it asks) and the address to change. Built from the kit, like the composer.

import { Show, createResource, createSignal, onCleanup, onMount, type JSX } from 'solid-js';
import { Avatar, Button, Callout, Divider, Field, Grid, Inline, Input, Kbd, OneTimeCode, Pill, Stack, Text } from '@wisp/ui';
import { DEFAULT_WISP, wispAddress } from '../api.ts';
import { ext } from '../chrome.ts';
import { t } from '../i18n.ts';
import type { PairView, PickMode, ToWorker } from '../wire.ts';

const chrome = ext();
const send = <T,>(m: ToWorker): Promise<T> => chrome.runtime.sendMessage<T>(m);

/** Pages Chrome keeps extensions out of (chrome://, the Web Store, the new tab page). */
const pickable = (url: string | undefined): boolean => url === undefined || /^(https?|file):/.test(url);

/** `127.0.0.1:4477`: the address without its scheme, as the foot shows it. */
const hostOf = (a: string): string => a.replace(/^https?:\/\//, '');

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

  const paired = (): boolean => pair().state === 'paired';
  const status = (): JSX.Element => {
    const s = pair().state;
    if (s === 'paired') return <Pill tone="good" dot variant="plain" size="sm">{t('popup.paired')}</Pill>;
    if (s === 'asking') return <Pill tone="warn" dot live variant="plain" size="sm">{t('popup.waiting')}</Pill>;
    return <Pill tone="neutral" dot variant="plain" size="sm">{t('popup.refused')}</Pill>;
  };
  const openWisp = (): void => void chrome.tabs.create({ url: wisp() });

  return (
    <Stack gap="3" pad="4" part="chrome.popup">
      <Inline gap="2" justify="between">
        <Inline gap="2">
          <Avatar name="wisp" src="icon-32.png" size="sm" shape="square" />
          <Text weight="semibold">{t('popup.title')}</Text>
        </Inline>
        {status()}
      </Inline>

      <Show when={paired()}>
        <Show when={pickable(tab()?.url)} fallback={<Callout tone="info">{t('popup.cantHere')}</Callout>}>
          <Button variant="primary" icon="target" fill onClick={() => point('point')} title={t('popup.pointHint')}>
            {t('popup.point')}
          </Button>
          <Grid columns={2} gap="2">
            <Button variant="secondary" icon="expand" fill onClick={() => point('area')} title={t('popup.areaHint')}>
              {t('popup.area')}
            </Button>
            <Button variant="secondary" icon="file" fill onClick={() => point('page')} title={t('popup.pageHint')}>
              {t('popup.page')}
            </Button>
          </Grid>
          <Text size="xs" tone="muted">
            {t('popup.orPress')} <Kbd inline keys={['⌥', '⇧', 'W']} />
            {t('popup.orRightClick')}
          </Text>
        </Show>
        <Divider />
        <Inline gap="2" justify="between">
          <Text size="xs" tone="muted" mono>
            {hostOf(wisp())}
          </Text>
          <Inline gap="1">
            <Button size="sm" variant="ghost" onClick={openWisp}>
              {t('popup.openWisp')}
            </Button>
            <Button size="sm" variant="ghost" onClick={() => void send({ t: 'unpair' })}>
              {t('popup.disconnect')}
            </Button>
          </Inline>
        </Inline>
      </Show>

      <Show when={pair().state === 'asking' ? (pair() as { code: string }) : undefined}>
        {(p) => (
          <Stack gap="2">
            <Text size="sm">{t('popup.asking')}</Text>
            <OneTimeCode code={p().code} />
            <Text size="sm" tone="muted">
              {t('popup.askingCode', { code: p().code })}
            </Text>
            <Grid columns={2} gap="2">
              <Button variant="primary" fill onClick={openWisp}>
                {t('popup.openWisp')}
              </Button>
              <Button variant="secondary" fill onClick={() => void chrome.storage.local.set({ pair: { state: 'none' } })}>
                {t('popup.cancel')}
              </Button>
            </Grid>
          </Stack>
        )}
      </Show>

      <Show when={pair().state === 'none' || pair().state === 'refused'}>
        <Show when={pair().state === 'refused' && (pair() as { why: string }).why}>{(why) => <Callout tone="warn">{why()}</Callout>}</Show>
        <Button variant="primary" fill onClick={() => void send({ t: 'pair' })}>
          {pair().state === 'refused' ? t('popup.tryAgain') : t('popup.connect')}
        </Button>
        <Text size="xs" tone="muted">
          {t('popup.connectWhy')} {t('popup.off')}
        </Text>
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
      </Show>
    </Stack>
  );
}
