// The toolbar popup (ADR-0191 §1, ADR-0235). Connected: Point at something, the one filled button, with Area and Whole page
// under it, then which wisp it talks to and whether that answers, Open wisp and Disconnect. Before that: Connect, or the code
// wisp shows while it asks, and the address to change. It's drawn once what Chrome kept is read, so it never changes size
// under the pointer as it opens.

import { Match, Show, Switch, createEffect, createResource, createSignal, onCleanup, onMount, type JSX } from 'solid-js';
import { DEFAULT_WISP, client, hostOf, isHere, wispAddress } from '../api.ts';
import { ext } from '../chrome.ts';
import { t } from '../i18n.ts';
import type { IconName } from '../icons.ts';
import { AtWork, Button, Icon } from '../ui.tsx';
import type { PairView, PickMode, ToWorker } from '../wire.ts';

const chrome = ext();
const send = <T,>(m: ToWorker): Promise<T> => chrome.runtime.sendMessage<T>(m);

/** Pages Chrome keeps extensions out of (chrome://, the Web Store, the new tab page). */
const pickable = (url: string | undefined): boolean => url === undefined || /^(https?|file):/.test(url);

const SHORTCUT = /mac/i.test(navigator.platform) ? '⌥⇧W' : 'Alt+Shift+W';

export function Popup(): JSX.Element {
  const [pair, setPair] = createSignal<PairView | undefined>();
  const [wisp, setWisp] = createSignal(DEFAULT_WISP);
  const [typed, setTyped] = createSignal('');
  const [bad, setBad] = createSignal(false);
  const [asked, setAsked] = createSignal(false);
  const [tab] = createResource(async () => (await chrome.tabs.query({ active: true, currentWindow: true }))[0] ?? null);

  const load = async (): Promise<void> => {
    const v = await chrome.storage.local.get(['pair', 'wisp', 'key', 'pairId']);
    const p = (v['pair'] as PairView | undefined) ?? { state: 'none' };
    const w = typeof v['wisp'] === 'string' && v['wisp'] ? v['wisp'] : DEFAULT_WISP;
    setWisp(w);
    setTyped(w);
    setPair(typeof v['key'] === 'string' && p.state !== 'asking' ? { state: 'paired', id: typeof v['pairId'] === 'string' ? v['pairId'] : '' } : p);
    setAsked(false);
    // a request the worker stopped waiting on (Chrome stops idle workers): wait on it again
    if (p.state === 'asking') void send({ t: 'pair', resume: true });
  };
  // what the prompt box will need, while you're still choosing how to point
  createEffect(() => {
    const url = tab()?.url;
    if (is('paired') && url && pickable(url)) void send({ t: 'warm', url });
  });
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
    if (!isHere(a) && !(await chrome.permissions.request({ origins: [`${a}/*`] }))) return;
    if (a !== wisp()) {
      await chrome.storage.local.remove(['key', 'pairId']);
      await chrome.storage.local.set({ wisp: a, pair: { state: 'none' } });
    }
  };

  const is = (...s: PairView['state'][]): boolean => ((p) => p !== undefined && s.includes(p.state))(pair());
  const openWisp = (): void => void chrome.tabs.create({ url: wisp() });

  return (
    <Show when={pair() !== undefined && tab.state === 'ready'}>
      <main data-ui="popup">
        <div data-ui="brand">
          <img src="icon-48.png" alt="" />
          {t('popup.title')}
        </div>
        <Switch>
          <Match when={is('paired')}>
            <Show when={pickable(tab()?.url)} fallback={<p data-ui="say">{t('popup.cantHere')}</p>}>
              <Button main onPress={() => point('point')}>
                <Icon name="pointer" />
                {t('popup.point')}
                <span data-key="">{SHORTCUT}</span>
              </Button>
              <Line icon="area" name={t('popup.area')} says={t('popup.areaHint')} onPress={() => point('area')} />
              <Line icon="app" name={t('popup.page')} says={t('popup.pageHint')} onPress={() => point('page')} />
              <p data-ui="small">{t('popup.rightClick')}</p>
            </Show>
            <div data-ui="rule" />
            <Where wisp={wisp()} />
            <Line icon="open" name={t('popup.openWisp')} onPress={openWisp} />
            <Line icon="x" name={t('popup.disconnect')} onPress={() => void send({ t: 'unpair' })} />
          </Match>
          <Match when={is('asking')}>
            <p data-ui="say">{t('popup.asking')}</p>
            <p data-ui="code">{(pair() as { code?: string }).code}</p>
            <p data-ui="wait" data-tone="mut">
              <AtWork />
              {t('popup.waiting')}
            </p>
            <div data-ui="two">
              <Button main onPress={openWisp}>
                {t('popup.openWisp')}
              </Button>
              <Button onPress={() => void chrome.storage.local.set({ pair: { state: 'none' } })}>{t('popup.cancel')}</Button>
            </div>
          </Match>
          <Match when={is('none', 'refused')}>
            <Show when={is('refused')} fallback={<p data-ui="say">{t('popup.what')}</p>}>
              <p data-ui="alert" role="alert">
                {(pair() as { why?: string }).why}
              </p>
            </Show>
            <Button
              main
              onPress={() => {
                if (asked()) return;
                setAsked(true);
                void send({ t: 'pair' });
              }}
            >
              <Show when={asked()} fallback={is('refused') ? t('popup.tryAgain') : t('popup.connect')}>
                <AtWork />
                {t('popup.connecting')}
              </Show>
            </Button>
            <p data-ui="small">{t('popup.connectWhy')}</p>
            <div data-ui="rule" />
            <label data-ui="field">
              <span data-ui="small">{t('popup.address')}</span>
              <span data-ui="address">
                <input
                  data-ui="input"
                  type="text"
                  value={typed()}
                  autocapitalize="off"
                  autocomplete="off"
                  spellcheck={false}
                  aria-invalid={bad()}
                  onInput={(e) => {
                    setTyped(e.currentTarget.value);
                    setBad(false);
                  }}
                  onKeyDown={(e) => e.key === 'Enter' && void save()}
                />
                <Show when={typed() !== wisp()}>
                  <Button onPress={() => void save()}>{t('popup.save')}</Button>
                </Show>
              </span>
            </label>
            <Show when={bad()}>
              <p data-ui="alert" role="alert">
                {t('popup.badAddress')}
              </p>
            </Show>
          </Match>
        </Switch>
      </main>
    </Show>
  );
}

function Line(props: { readonly icon: IconName; readonly name: string; readonly says?: string; readonly onPress: () => void }): JSX.Element {
  return (
    <button type="button" data-ui="row" onClick={() => props.onPress()}>
      <Icon name={props.icon} />
      {props.name}
      <span data-ui="grow" />
      <Show when={props.says}>
        <span data-key="">{props.says}</span>
      </Show>
    </button>
  );
}

/** Which wisp it talks to, and whether that one answers. The same two lines either way. */
function Where(props: { readonly wisp: string }): JSX.Element {
  const [alive] = createResource(
    () => props.wisp,
    (w) => client({ wisp: w }).alive(),
  );
  const down = (): boolean => alive() === false;
  const where = (): string => (isHere(props.wisp) ? t('popup.here', { host: hostOf(props.wisp) }) : hostOf(props.wisp));
  return (
    <div data-ui="row" data-two="" role="status">
      <span data-ui="state" data-tone={down() ? 'ask' : alive() ? 'fin' : 'mut'}>
        <i />
      </span>
      <span data-ui="cut">
        {down() ? (isHere(props.wisp) ? t('popup.stopped') : t('popup.away')) : t('popup.connected')}
        <small>{down() && isHere(props.wisp) ? t('popup.stopped.hint') : where()}</small>
      </span>
    </div>
  );
}
