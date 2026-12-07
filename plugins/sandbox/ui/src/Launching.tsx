// A `/sandbox` launch's page (ADR-0047; the owner's 2026-11-25 report): the task's first line with the Sandbox pill
// from the first frame, and its launch row as it goes: a box that builds itself while the sandbox is made, started and gets the
// project, step by step; Claude's sign-in for sandboxes right here when it's missing (Sign in → the browser → this
// task goes on by itself, no trip to Settings); or why it didn't start, with Try again. Started: the task opens (after
// what the project's `.wisp/sandbox.sh` said, when it failed: the task runs without what it sets up).
import { Show, createEffect, createMemo, createSignal, onCleanup, type JSX } from 'solid-js';
import { entityKey, type PeerId, type PluginClient } from '@wisp/client';
import { useShell } from '@wisp/shell';
import { BuildBox, Button, Callout, Code, Icon, Inline, Input, Pill, Stack, Steps, Text, useSignal } from '@wisp/ui';
import { claudeBegin, claudeCode, dismiss, retry, type SigninRow } from './commands.ts';
import { t } from './i18n.ts';
import { LAUNCH, LAUNCHES_TOPIC, setupFailed, stepsOf, type LaunchRow } from './launches.ts';
import { SIGNIN } from './signin-kind.ts';
import type { LaunchingParams } from './views.ts';
import './i18n/lazy.ts';

/** past this many characters a failure's reason is cut to three lines, with Show all */
const LONG_ERROR = 200;

export default function Launching(props: { readonly client: PluginClient; readonly params: LaunchingParams }): JSX.Element {
  const c = props.client;
  const shell = useShell();
  const peer = c.home as PeerId;
  const scope = c.scope.child('sandbox-launching');
  onCleanup(() => scope.dispose());
  c.watch(peer, LAUNCHES_TOPIC, scope);
  const row = useSignal(c.entities.row<LaunchRow>(LAUNCH, entityKey(peer, props.params.id)));
  const launch = (): LaunchRow | undefined => row() as LaunchRow | undefined;
  const signinRow = useSignal(c.entities.row<SigninRow>(SIGNIN, entityKey(peer, 'claude')));
  const signin = (): SigninRow | undefined => signinRow() as SigninRow | undefined;
  const title = (): string => launch()?.title || props.params.prompt?.split('\n').find((l) => l.trim())?.trim().slice(0, 80) || '';
  // started with its `.wisp/sandbox.sh` failed: what it said, kept here (the row goes a minute after the start)
  const [setup, setSetup] = createSignal<{ readonly tail: string; readonly peer: string; readonly task: string } | undefined>();
  const state = createMemo(() => (setup() ? 'setup' : (launch()?.state ?? (props.params.prompt ? 'preparing' : 'gone'))));

  // started: the task itself, once; a failed setup is shown first, with the task a click away
  let opened = false;
  const openTask = (peerId: string, task: string): void => c.navigate({ t: 'openTask', id: entityKey(peerId as PeerId, task) as never });
  createEffect(() => {
    const l = launch();
    if (!opened && l?.state === 'started' && l.peer && l.task) {
      opened = true;
      const tail = setupFailed(l);
      if (tail === undefined) openTask(l.peer, l.task);
      else setSetup({ tail, peer: l.peer, task: l.task });
    }
  });

  // the sign-in: Sign in opens Claude's page in the browser; the browser finishing it moves the launch on (server side)
  const [starting, setStarting] = createSignal(false);
  const [code, setCode] = createSignal('');
  const [sending, setSending] = createSignal(false);
  const signIn = (): void => {
    setStarting(true);
    void c.run(claudeBegin, { peer }).then(
      // `claude setup-token` opens the browser itself; Open the page again is there when it didn't
      () => setStarting(false),
      (e: unknown) => {
        setStarting(false);
        shell.toast.show(e instanceof Error ? e.message : String(e));
      },
    );
  };
  const sendCode = (): void => {
    if (!code().trim()) return;
    setSending(true);
    void c.run(claudeCode, { peer, code: code() }).finally(() => setSending(false));
  };
  const inBrowser = (): boolean => signin()?.state === 'link' || signin()?.state === 'waiting' || signin()?.state === 'saving';
  const [whole, setWhole] = createSignal(false);
  const again = (): void => void c.run(retry, { peer, id: props.params.id });
  // Dismiss a failed launch, or Cancel one still under way (the server stops it and deletes the box it made)
  const drop = (): void => {
    void c.run(dismiss, { peer, id: props.params.id });
    c.navigate({ t: 'home' });
  };

  const look = (): 'working' | 'waiting' | 'failed' => (state() === 'failed' ? 'failed' : state() === 'signin' ? 'waiting' : 'working');
  return (
    <Stack gap="5" pad="6" part="sandbox.launching">
      <Inline gap="2">
        <Text weight="semibold" size="lg" truncate>
          {title()}
        </Text>
        <Pill tone="neutral" variant="outline" part="sandbox.pill">
          <Inline gap="1">
            <Icon name="box" size="sm" />
            {t('sandbox.pill')}
          </Inline>
        </Pill>
      </Inline>
      <Show
        when={state() !== 'gone'}
        fallback={
          <Stack gap="3">
            <Text tone="muted">{t('sandbox.gone')}</Text>
            <span>
              <Button size="sm" variant="secondary" icon="back" onClick={() => c.navigate({ t: 'home' })}>
                {t('sandbox.back')}
              </Button>
            </span>
          </Stack>
        }
      >
        <Show when={state() === 'setup'}>
          {/* the sandbox is up and the task runs there: what the project's setup said, and the task a click away */}
          <Steps items={stepsOf(undefined).map((s) => ({ ...s, status: 'done' as const }))} part="sandbox.launching.steps" />
          <Callout tone="warn" title={t('sandbox.setup.failed')} part="sandbox.launching.setup">
            <Stack gap="2">
              <Text size="sm">{t('sandbox.setup.failed.hint')}</Text>
              {/* up to 4000 chars: a dozen lines, scrolled to the end where the error is, so Open the task stays on screen */}
              <Code block plain wrap lines={12} tail part="sandbox.launching.setup.tail">
                {setup()?.tail ?? ''}
              </Code>
            </Stack>
          </Callout>
          <span>
            <Button size="sm" variant="primary" onClick={() => setup() && openTask(setup()?.peer ?? '', setup()?.task ?? '')} part="sandbox.launching.open">
              {t('sandbox.list.open')}
            </Button>
          </span>
        </Show>
        <Show when={state() !== 'setup'}>
          <BuildBox state={look()} part="sandbox.launching.box">
            <Show when={state() === 'preparing' || state() === 'started'}>
              <Text weight="semibold" size="md">
                {t('sandbox.preparing')}
              </Text>
              <Text size="sm" tone="muted" align="center">
                {t('sandbox.preparing.hint')}
              </Text>
            </Show>
            <Show when={state() === 'signin'}>
              <Icon name="lock" size="lg" />
              <Text weight="semibold" size="md">
                {inBrowser() ? t('sandbox.signin.browser') : t('sandbox.signin.title')}
              </Text>
              <Text size="sm" tone="muted" align="center">
                {inBrowser() ? t('sandbox.signin.browser.hint') : t('sandbox.signin.lede')}
              </Text>
              <Show
                when={inBrowser()}
                fallback={
                  <Button variant="primary" icon="lock" loading={starting()} onClick={signIn} part="sandbox.launching.signin">
                    {t('sandbox.signin.go')}
                  </Button>
                }
              >
                <Show when={signin()?.state === 'saving'} fallback={
                  <Show when={signin()?.link}>
                    {(link) => (
                      <Button size="sm" variant="secondary" icon="web" onClick={() => void shell.platform.openExternal(link())}>
                        {t('sandbox.signin.reopen')}
                      </Button>
                    )}
                  </Show>
                }>
                  <Button size="sm" variant="secondary" loading>
                    {t('sandbox.claude.saving')}
                  </Button>
                </Show>
              </Show>
            </Show>
            <Show when={state() === 'failed'}>
              <Text weight="semibold" size="md">
                {t('sandbox.failed')}
              </Text>
            </Show>
          </BuildBox>
        </Show>
        <Show when={state() === 'signin' && signin()?.state === 'link'}>
          <Inline gap="2" part="sandbox.launching.code">
            <Input size="sm" value={code()} onInput={setCode} placeholder={t('sandbox.signin.code')} aria-label={t('sandbox.signin.code')} onKeyDown={(e) => e.key === 'Enter' && sendCode()} />
            <Button size="sm" variant="secondary" disabled={!code().trim()} loading={sending()} onClick={sendCode}>
              {t('sandbox.claude.send')}
            </Button>
          </Inline>
        </Show>
        <Show when={signin()?.state === 'failed' && state() === 'signin'}>
          <Callout tone="bad" title={t('sandbox.claude.failed')} part="sandbox.launching.signin-error">
            {signin()?.error ?? ''}
          </Callout>
        </Show>
        <Show when={state() === 'preparing' || state() === 'started' || state() === 'failed'}>
          <Steps items={stepsOf(launch())} part="sandbox.launching.steps" />
        </Show>
        <Show when={state() === 'preparing' || state() === 'signin'}>
          {/* changed your mind while it comes up (the owner's 2026-12-07 report): stop it, its sandbox goes too */}
          <span>
            <Button size="sm" variant="secondary" icon="x" onClick={drop} part="sandbox.launching.cancel">
              {t('sandbox.cancel')}
            </Button>
          </span>
        </Show>
        <Show when={state() === 'failed'}>
          {/* why, in three lines at most (a git error once filled the screen); the rest a click away */}
          <Callout
            tone="bad"
            part="sandbox.launching.error"
            action={
              <Show when={(launch()?.error ?? '').length > LONG_ERROR}>
                <Button size="sm" variant="ghost" onClick={() => setWhole(!whole())} part="sandbox.launching.error.more">
                  {whole() ? t('sandbox.failed.less') : t('sandbox.failed.more')}
                </Button>
              </Show>
            }
          >
            <Text size="sm" breakAnywhere {...(whole() ? {} : { lines: 3 as const })} part="sandbox.launching.error.reason">
              {launch()?.error || t('sandbox.failed')}
            </Text>
          </Callout>
          <Inline gap="2">
            <Button size="sm" variant="primary" icon="rotate" onClick={again}>
              {t('sandbox.retry')}
            </Button>
            <Button size="sm" variant="ghost" onClick={drop}>
              {t('sandbox.dismiss')}
            </Button>
          </Inline>
        </Show>
      </Show>
    </Stack>
  );
}
