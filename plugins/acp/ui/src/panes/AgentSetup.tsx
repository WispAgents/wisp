// An added ACP agent's own rows in its Settings → Agents detail (ADR-0158, the picked mock's agent detail), after what
// every harness shows: what its last Test found (and Test), its command (Edit), its env (a secret's value never shown,
// only Set), and Remove. Nothing for a harness that isn't an ACP agent.
import { createSignal, For, onCleanup, Show, type JSX } from 'solid-js';
import { entityKey, type DeepReadonly } from '@wisp/client';
import { useShell, type ExtensionProps } from '@wisp/shell';
import { Button, CopyCommand, Dialog, Field, Inline, Input, Pill, SettingsGroup, SettingsNote, SettingsRow, Stack, Switch, Text, useSignal, Wrap } from '@wisp/ui';
import { removeAgent, testAgent, updateAgent } from '../commands.ts';
import { ago, caps, envKeyOk, looksSecret, testSays } from '../lib.ts';
import { SignInSteps } from './SignIn.tsx';
import { AGENT, TOPIC, type AgentRow, type EnvVar, type Fix } from '../types.ts';
import { t } from '../i18n.ts';
import '../i18n/lazy.ts';

const quiet = (p: Promise<unknown>): void => {
  p.catch(() => {}); // the shell's onError shows the rollback toast
};

export default function AgentSetup(props: ExtensionProps): JSX.Element {
  const c = props.client;
  const peer = c.home;
  const scope = c.scope.child('acp-agent');
  onCleanup(() => scope.dispose());
  c.watch(peer, TOPIC, scope);
  const row = useSignal(c.entities.row<AgentRow>(AGENT, entityKey(peer, props.id ?? '')));
  return <Show when={row()}>{(r) => <Setup c={c} row={r()} />}</Show>;
}

function Setup(props: { readonly c: ExtensionProps['client']; readonly row: DeepReadonly<AgentRow> }): JSX.Element {
  const c = props.c;
  const peer = c.home;
  const shell = useShell();
  const r = (): DeepReadonly<AgentRow> => props.row;
  const [editing, setEditing] = createSignal(false);
  const [line, setLine] = createSignal('');
  // the env var whose box is open: an existing one (Change) or a new one ('' key)
  const [envOf, setEnvOf] = createSignal<DeepReadonly<EnvVar> | undefined>();
  const [removing, setRemoving] = createSignal(false);
  const said = (): ReturnType<typeof testSays> => testSays(r());
  const copy = (cmd: string): void => {
    void navigator.clipboard?.writeText(cmd).then(
      () => shell.toast.show(t('acp.copied')),
      () => {},
    );
  };
  const when = (): string => {
    const at = r().test?.at ?? 0;
    if (!at) return t('acp.test.title');
    const a = ago(at, Date.now());
    return a.unit === 'now' ? t('acp.test.lastNow') : t(`acp.test.last.${a.unit}`, { n: a.n });
  };
  const saveLine = (): void => {
    const l = line().trim();
    setEditing(false);
    if (l !== '' && l !== r().line) quiet(c.run(updateAgent, { peer, id: r().id, command: l }).then(() => c.run(testAgent, { peer, id: r().id })));
  };
  return (
    <>
      <SettingsGroup part="acp.detail" title={t('acp.detail.title')}>
        <SettingsRow
          part="acp.test"
          title={when()}
          description={
            <Stack gap="2">
            <Show when={said().kind !== 'failed'} fallback={<Text size="sm" tone="bad">{(said() as { error: string }).error || t('acp.test.failed')}</Text>}>
              {(() => {
                const s = said();
                if (s.kind === 'testing') return t('acp.test.running');
                if (s.kind === 'never') return t('acp.test.never');
                if (s.kind === 'signedOut') return t('acp.test.signedOut', { who: s.who });
                if (s.kind === 'ok') return t('acp.test.ok', { who: s.who });
                return '';
              })()}
            </Show>
            {/* signed out with a reason: a saved key it turned down (ADR-0165) */}
            <Show when={said().kind === 'signedOut' && r().test?.error}>
              {(e) => (
                <Text size="sm" tone="bad">
                  {e()}
                </Text>
              )}
            </Show>
            {/* what it can do, from the last good Test */}
            <Show when={caps(r().test).length > 0}>
              <Wrap gap="3">
                <For each={caps(r().test)}>
                  {(k) => (
                    <Pill tone="good" dot variant="plain" size="sm" part="acp.cap">
                      {t(`acp.cap.${k}`)}
                    </Pill>
                  )}
                </For>
              </Wrap>
            </Show>
            </Stack>
          }
          control={
            <Button size="sm" part="acp.test.run" disabled={r().testing} onClick={() => quiet(c.run(testAgent, { peer, id: r().id }))}>
              {r().testing ? t('acp.test.testing') : t('acp.test.run')}
            </Button>
          }
        />
        {/* a failed Test's one fix (ADR-0164): install what's missing, start it in its ACP mode, add the key it asked for */}
        <Show when={!r().testing && r().test?.ok === false && r().test?.fix}>
          {(f) => (
            <FixRow
              fix={f()}
              onLine={(l) => quiet(c.run(updateAgent, { peer, id: r().id, command: l }))}
              onKey={(key) => setEnvOf({ key, secret: true, value: '', set: false })}
              onRetry={() => quiet(c.run(testAgent, { peer, id: r().id }))}
              onCopy={copy}
            />
          )}
        </Show>
        {/* signed out: its own ways to sign in, here (ADR-0164) */}
        <SignInSteps c={c} row={r()} />
        <SettingsRow
          part="acp.command"
          title={t('acp.command.title')}
          description={
            <Show when={editing()} fallback={<CopyCommand command={r().line} label={t('acp.command.copy')} onCopy={copy} />}>
              <Input
                size="sm"
                mono
                aria-label={t('acp.command.title')}
                value={line()}
                onInput={setLine}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') saveLine();
                  if (e.key === 'Escape') setEditing(false);
                }}
              />
            </Show>
          }
          control={
            <Show
              when={editing()}
              fallback={
                <Button
                  size="sm"
                  variant="ghost"
                  part="acp.command.edit"
                  onClick={() => {
                    setLine(r().line);
                    setEditing(true);
                  }}
                >
                  {t('acp.command.edit')}
                </Button>
              }
            >
              <Inline gap="2">
                <Button size="sm" variant="ghost" onClick={() => setEditing(false)}>
                  {t('acp.cancel')}
                </Button>
                <Button size="sm" variant="primary" part="acp.command.save" onClick={saveLine}>
                  {t('acp.save')}
                </Button>
              </Inline>
            </Show>
          }
        />
        {/* its env, one row each (a secret's value never shown: Set or Not set), then a row to add one */}
        <For each={r().env}>
          {(e) => (
            <SettingsRow
              part="acp.env.row"
              title={e.key}
              description={e.secret ? t('acp.env.secret') : e.value}
              control={
                <Inline gap="3">
                  <Show when={e.secret}>
                    <Pill tone={e.set ? 'good' : 'warn'} dot variant="plain" size="sm">
                      {e.set ? t('acp.env.set') : t('acp.env.unset')}
                    </Pill>
                  </Show>
                  <Button size="sm" variant="ghost" part="acp.env.change" onClick={() => setEnvOf(e)}>
                    {t('acp.env.change')}
                  </Button>
                </Inline>
              }
            />
          )}
        </For>
        <SettingsRow
          part="acp.env.add"
          title={t('acp.env.addRow')}
          description={t('acp.env.addHint')}
          control={
            <Button size="sm" variant="ghost" part="acp.env.add.open" onClick={() => setEnvOf({ key: '', secret: false, value: '', set: false })}>
              {t('acp.addButton')}
            </Button>
          }
        />
        <SettingsRow
          part="acp.remove"
          title={t('acp.remove.title')}
          description={t('acp.remove.hint')}
          control={
            <Button size="sm" variant="ghost" tone="bad" part="acp.remove.open" onClick={() => setRemoving(true)}>
              {t('acp.removeButton')}
            </Button>
          }
        />
      </SettingsGroup>
      <SettingsNote part="acp.detail.note" after={10} inset>
        {t('acp.note.permissions')}
      </SettingsNote>
      <Show when={envOf()}>
        {(e) => (
          <EnvBox
            env={e()}
            name={r().name}
            onSave={(key, value, secret) => {
              setEnvOf(undefined);
              quiet(c.run(updateAgent, { peer, id: r().id, env: [{ key, value, secret }] }));
            }}
            onDrop={(key) => {
              setEnvOf(undefined);
              quiet(c.run(updateAgent, { peer, id: r().id, env: [{ key, value: '', secret: false }] }));
            }}
            onClose={() => setEnvOf(undefined)}
          />
        )}
      </Show>
      <Dialog
        open={removing()}
        onOpenChange={(o) => {
          if (!o) setRemoving(false);
        }}
        role="alertdialog"
        size="sm"
        title={t('acp.remove.ask', { name: r().name })}
        part="acp.remove.confirm"
        footer={
          <Inline gap="3" justify="end">
            <Button variant="ghost" size="sm" onClick={() => setRemoving(false)}>
              {t('acp.cancel')}
            </Button>
            <Button
              variant="danger"
              size="sm"
              part="acp.remove.yes"
              onClick={() => {
                setRemoving(false);
                quiet(c.run(removeAgent, { peer, id: r().id }));
              }}
            >
              {t('acp.removeButton')}
            </Button>
          </Inline>
        }
      >
        <Text as="p" tone="muted">
          {t('acp.remove.detail')}
        </Text>
      </Dialog>
    </>
  );
}

/** Set an env var: a new one (its name, its value, Secret on for a key or token), or a new value for one it has. */
function EnvBox(props: {
  readonly env: DeepReadonly<EnvVar>;
  readonly name: string;
  readonly onSave: (key: string, value: string, secret: boolean) => void;
  readonly onDrop: (key: string) => void;
  readonly onClose: () => void;
}): JSX.Element {
  const isNew = props.env.key === '';
  const [key, setKey] = createSignal(props.env.key);
  const [value, setValue] = createSignal(props.env.secret ? '' : props.env.value);
  const [secret, setSecret] = createSignal(props.env.secret);
  const [tried, setTried] = createSignal(false);
  // the Name box (a new one), else the Value box: where typing starts
  let first: HTMLInputElement | undefined;
  const keyError = (): string | undefined => (tried() && !envKeyOk(key()) ? t('acp.env.keyBad') : undefined);
  const save = (): void => {
    setTried(true);
    if (!envKeyOk(key())) return;
    props.onSave(key(), value(), secret());
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) props.onClose();
      }}
      size="sm"
      closeOnOutside={false}
      title={isNew ? t('acp.env.addTitle', { name: props.name }) : props.env.key}
      part="acp.env.box"
      initialFocus={() => first ?? null}
      footer={
        <Inline gap="3" justify="end">
          <Show when={!isNew}>
            <Button variant="ghost" size="sm" tone="bad" part="acp.env.drop" onClick={() => props.onDrop(props.env.key)}>
              {t('acp.env.drop')}
            </Button>
          </Show>
          <Button variant="ghost" size="sm" onClick={props.onClose}>
            {t('acp.cancel')}
          </Button>
          <Button variant="primary" size="sm" part="acp.env.save" onClick={save}>
            {t('acp.save')}
          </Button>
        </Inline>
      }
    >
      <Stack gap="4">
      <Show when={isNew}>
        <Field label={t('acp.env.key')} {...(keyError() && { error: keyError() as string })}>
          <Input
            mono
            ref={(el) => (first = el)}
            value={key()}
            placeholder={t('acp.env.keyExample')}
            onInput={(v) => {
              const k = v.trim().toUpperCase();
              setKey(k);
              setSecret(looksSecret(k));
            }}
          />
        </Field>
      </Show>
      <Field label={t('acp.env.value')} hint={secret() ? t('acp.env.secretHint') : t('acp.env.plainHint')}>
        <Input mono ref={(el) => (first ??= el)} type={secret() ? 'password' : 'text'} value={value()} placeholder={props.env.set ? t('acp.env.keep') : ''} onInput={setValue} onKeyDown={(e) => e.key === 'Enter' && save()} />
      </Field>
      <Show when={isNew}>
        <Inline gap="3">
          <Switch aria-label={t('acp.env.secretLabel')} checked={secret()} onChange={setSecret} />
          <Text size="sm">{t('acp.env.secretLabel')}</Text>
        </Inline>
      </Show>
      </Stack>
    </Dialog>
  );
}

/** A failed Test's fix: what's wrong in a line, and the button that fixes it. */
function FixRow(props: {
  readonly fix: DeepReadonly<Fix>;
  readonly onLine: (line: string) => void;
  readonly onKey: (key: string) => void;
  readonly onRetry: () => void;
  readonly onCopy: (cmd: string) => void;
}): JSX.Element {
  const shell = useShell();
  const f = (): DeepReadonly<Fix> => props.fix;
  const words = (): string => {
    switch (f().kind) {
      case 'install':
        return t('acp.fix.install', { what: f().what ?? '' });
      case 'args':
        return t('acp.fix.args', { line: f().line ?? '' });
      case 'key':
        return t('acp.fix.key', { env: f().env ?? '' });
      default:
        return t('acp.fix.retry');
    }
  };
  return (
    <SettingsRow
      part="acp.fix"
      title={t('acp.fix.title')}
      description={
        <Stack gap="2">
          <Text size="sm">{words()}</Text>
          <Show when={f().kind === 'install' && f().command}>{(cmd) => <CopyCommand command={cmd()} label={t('acp.command.copy')} onCopy={props.onCopy} />}</Show>
        </Stack>
      }
      control={
        <Inline gap="2">
          <Show when={f().kind === 'install' && f().url}>
            {(url) => (
              <Button size="sm" variant="primary" icon="external" part="acp.fix.get" onClick={() => shell.platform.openExternal(url())}>
                {t('acp.fix.get', { what: f().what ?? '' })}
              </Button>
            )}
          </Show>
          <Show when={f().kind === 'args' && f().line}>
            {(line) => (
              <Button size="sm" variant="primary" part="acp.fix.args" onClick={() => props.onLine(line())}>
                {t('acp.fix.useArgs')}
              </Button>
            )}
          </Show>
          <Show when={f().kind === 'key' && f().env}>
            {(env) => (
              <Button size="sm" variant="primary" part="acp.fix.key" onClick={() => props.onKey(env())}>
                {t('acp.fix.addKey')}
              </Button>
            )}
          </Show>
          <Show when={f().kind === 'retry'}>
            <Button size="sm" variant="primary" part="acp.fix.retry" onClick={props.onRetry}>
              {t('acp.test.run')}
            </Button>
          </Show>
        </Inline>
      }
    />
  );
}
