// Signing an ACP agent in without leaving wisp (ADR-0164): one row per way it signs in (its own sign-in page, its
// login command, a key), and while one runs the same steps box a built-in harness's sign-in shows (SettingsSignIn:
// open the page, the code, a code typed back). Settings → Agents' agent detail shows it under Test; the harness picker
// and Home show it for a signed-out ACP agent (`shell.runner:signin`), where wisp.accounts' sign-in can't help.
import { createSignal, For, onCleanup, Show, type JSX } from 'solid-js';
import { entityKey, type DeepReadonly, type PluginClient } from '@wisp/client';
import { useShell, type ExtensionProps } from '@wisp/shell';
import { Button, Field, Inline, Input, SettingsFieldRow, SettingsRow, SettingsSignIn, Stack, Text, useSignal } from '@wisp/ui';
import { signIn, signInCancel, signInInput } from '../commands.ts';
import { keyValues, signInMethods, wantsSignIn } from '../lib.ts';
import { AGENT, TOPIC, type AgentRow, type AuthMethod } from '../types.ts';
import { t } from '../i18n.ts';
import '../i18n/lazy.ts';

const quiet = (p: Promise<unknown>): void => {
  p.catch(() => {}); // the shell's onError shows the rollback toast
};

/** The harness picker's and Home's sign-in for a signed-out ACP agent; nothing for any other harness. */
export default function RunnerSignIn(props: ExtensionProps): JSX.Element {
  const c = props.client;
  const scope = c.scope.child('acp-runner-signin');
  onCleanup(() => scope.dispose());
  c.watch(c.home, TOPIC, scope);
  const row = useSignal(c.entities.row<AgentRow>(AGENT, entityKey(c.home, props.id ?? '')));
  return (
    <Show when={row()}>
      {(r) => (
        <Stack gap="2" part="acp.runner.signin">
          <Text weight="semibold">{t('acp.signIn.out', { name: r().name })}</Text>
          <Text size="sm" tone="muted">
            {t('acp.signIn.how')}
          </Text>
          <SignInSteps c={c} row={r()} compact />
        </Stack>
      )}
    </Show>
  );
}

/** Its sign-in rows (Settings) or buttons (`compact`: the picker), then the steps of the one under way. */
export function SignInSteps(props: { readonly c: PluginClient; readonly row: DeepReadonly<AgentRow>; readonly compact?: boolean }): JSX.Element {
  const c = props.c;
  const peer = c.home;
  const shell = useShell();
  const r = (): DeepReadonly<AgentRow> => props.row;
  // the key method whose boxes are open
  const [keyOf, setKeyOf] = createSignal<string | undefined>();
  const methods = (): DeepReadonly<AuthMethod>[] => signInMethods(r().test);
  const live = (): boolean => r().signing?.live === true;
  const start = (m: DeepReadonly<AuthMethod>): void => {
    if (m.kind === 'key') {
      setKeyOf(keyOf() === m.id ? undefined : m.id);
      return;
    }
    setKeyOf(undefined);
    quiet(c.run(signIn, { peer, id: r().id, method: m.id }));
  };
  // the pressed one's Sign in turns into its Cancel while it runs (as a built-in harness's sign-in does)
  const button = (m: DeepReadonly<AuthMethod>): JSX.Element => (
    <Show
      when={!(live() && r().signing?.method === m.id)}
      fallback={
        <Button size="sm" variant="ghost" part="acp.signIn.cancel" onClick={() => quiet(c.run(signInCancel, { peer, id: r().id }))}>
          {t('acp.cancel')}
        </Button>
      }
    >
      <Button
        size="sm"
        variant={m.kind === 'key' ? 'ghost' : 'primary'}
        {...(m.kind !== 'key' && { icon: 'lock' as const })}
        part="acp.signIn.start"
        disabled={live() || r().testing}
        onClick={() => start(m)}
      >
        {m.kind === 'key' ? t('acp.signIn.addKey') : t('acp.signIn.go')}
      </Button>
    </Show>
  );
  const methodWords = (m: DeepReadonly<AuthMethod>): string =>
    m.description || (m.kind === 'key' ? t('acp.signIn.kind.key') : m.kind === 'terminal' ? t('acp.signIn.kind.terminal') : t('acp.signIn.kind.agent'));
  // under a method's row: its key boxes, or its sign-in's steps (the page, the code, a code typed back, why it failed)
  const under = (m: DeepReadonly<AuthMethod>): JSX.Element => (
    <>
      <Show when={keyOf() === m.id}>
        {/* under a settings row the boxes keep the row's padding, as the sign-in steps do with `inset` */}
        <Show when={props.compact !== true} fallback={<KeyBoxes c={c} row={r()} method={m} onDone={() => setKeyOf(undefined)} />}>
          <SettingsFieldRow part="acp.signIn.keyRow">
            <KeyBoxes c={c} row={r()} method={m} onDone={() => setKeyOf(undefined)} />
          </SettingsFieldRow>
        </Show>
      </Show>
      <Show when={r().signing?.method === m.id && r().signing}>
        {(s) => (
          <SettingsSignIn
            part="acp.signIn.steps"
            inset={props.compact !== true}
            url={s().link ?? ''}
            code={s().code}
            paste={s().live && s().input}
            error={s().live ? undefined : s().error}
            labels={{
              // a key method's login (Vertex AI's Google Cloud sign-in, ADR-0167) runs as a terminal one does
              starting: m.kind === 'agent' ? t('acp.signIn.startingAgent', { name: r().name }) : t('acp.signIn.startingLogin'),
              openStep: t('acp.signIn.openStep'),
              open: t('acp.signIn.open'),
              codeStep: t('acp.signIn.codeStep'),
              copy: t('acp.signIn.copy'),
              copied: t('acp.copied'),
              waiting: t('acp.signIn.waiting'),
              pasteStep: t('acp.signIn.pasteStep'),
              paste: t('acp.signIn.paste'),
              send: t('acp.signIn.send'),
              checking: t('acp.signIn.checking'),
            }}
            onOpen={(url) => shell.platform.openExternal(url)}
            onCopy={(code) => navigator.clipboard?.writeText(code) ?? Promise.reject(new Error('no clipboard'))}
            onSend={(text) => quiet(c.run(signInInput, { peer, id: r().id, text }))}
          />
        )}
      </Show>
    </>
  );
  return (
    <Show when={wantsSignIn(r())}>
      <Show
        when={methods().length > 0}
        fallback={
          <Text size="sm" tone="muted" part="acp.signIn.none">
            {t('acp.signIn.noMethods', { name: r().name })}
          </Text>
        }
      >
        <Show
          when={props.compact}
          fallback={
            <For each={methods()}>
              {(m) => (
                <>
                  <SettingsRow part="acp.signIn.method" title={m.name} description={methodWords(m)} control={button(m)} />
                  {under(m)}
                </>
              )}
            </For>
          }
        >
          <Stack gap="2">
            <For each={methods()}>
              {(m) => (
                <>
                  <Inline gap="3" align="center">
                    {button(m)}
                    <Text size="sm">{m.name}</Text>
                  </Inline>
                  {under(m)}
                </>
              )}
            </For>
          </Stack>
        </Show>
      </Show>
    </Show>
  );
}

/** A key method's boxes, one per env var it names, then Save and sign in. Kept as the agent's secrets. */
function KeyBoxes(props: { readonly c: PluginClient; readonly row: DeepReadonly<AgentRow>; readonly method: DeepReadonly<AuthMethod>; readonly onDone: () => void }): JSX.Element {
  const shell = useShell();
  const [typed, setTyped] = createSignal<Record<string, string>>({});
  const [missing, setMissing] = createSignal<string | undefined>();
  const [oneOf, setOneOf] = createSignal<string | undefined>();
  const save = (): void => {
    const k = keyValues(props.method, typed());
    if (k.missing) {
      setMissing(k.missing);
      return;
    }
    if (k.oneOf) {
      setOneOf(t('acp.signIn.oneOf', { groups: k.oneOf.map((g) => g.join(t('acp.signIn.and'))).join(t('acp.signIn.or')) }));
      return;
    }
    props.onDone();
    quiet(props.c.run(signIn, { peer: props.c.home, id: props.row.id, method: props.method.id, values: k.values }));
  };
  return (
    <Stack gap="3" part="acp.signIn.keys">
      <For each={props.method.vars ?? []}>
        {(v, i) => (
          <Field
            label={v.label || v.name}
            hint={v.secret ? t('acp.env.secretHint') : t('acp.env.plainHint')}
            {...(missing() === (v.label || v.name) && { error: t('acp.signIn.needed') })}
          >
            <Input
              mono
              // the boxes open on a click, after the page loaded: the autofocus attribute alone does nothing then
              ref={(el) => i() === 0 && queueMicrotask(() => el.focus({ preventScroll: true }))}
              type={v.secret ? 'password' : 'text'}
              // boxes of a "one of" method aren't optional one by one: each shows its name
              placeholder={v.optional && !props.method.oneOf?.length ? t('acp.signIn.optional') : v.name}
              value={typed()[v.name] ?? ''}
              onInput={(x) => setTyped({ ...typed(), [v.name]: x })}
              onKeyDown={(e) => e.key === 'Enter' && save()}
            />
          </Field>
        )}
      </For>
      <Show when={oneOf()}>
        {(why) => (
          <Text size="sm" tone="bad" part="acp.signIn.oneOf">
            {why()}
          </Text>
        )}
      </Show>
      <Inline gap="3" justify="end">
        <Show when={props.method.link}>
          {(link) => (
            <Button size="sm" variant="ghost" icon="external" part="acp.signIn.getKey" onClick={() => shell.platform.openExternal(link())}>
              {t('acp.signIn.getKey')}
            </Button>
          )}
        </Show>
        <Button size="sm" variant="ghost" onClick={props.onDone}>
          {t('acp.cancel')}
        </Button>
        <Button size="sm" variant="primary" part="acp.signIn.saveKey" onClick={save}>
          {t('acp.signIn.saveKey')}
        </Button>
      </Inline>
    </Stack>
  );
}
