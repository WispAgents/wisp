// Add destination (ADR-0192 §7, mock A of design/mockups/sandbox-destinations.html): pick where sandboxes run (what
// this computer has first, with what it found), name it and fill its few fields (keys typed here go to this
// computer's secrets and never come back), then Set up runs its one-time setup and shows each step as it went. A
// refusal shows in the dialog, where it happened; the typed values stay so Set up can go again.
import { For, Match, Show, Switch, createMemo, createResource, createSignal, type JSX } from 'solid-js';
import type { PeerId, PluginClient } from '@wisp/client';
import { useShell } from '@wisp/shell';
import { Button, Callout, ChoiceTiles, Dialog, Field, Inline, Input, Skeleton, Stack, Steps, Text, type Step } from '@wisp/ui';
import { destAdd, destSetup, providers, type DestSetup, type ProviderView } from './dest-commands.ts';
import { configOf, freeName, missingFields, nameProblem, orderProviders, secretsOf, shownFields, startValues } from './dest-model.ts';
import { errorText } from './model.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

/** A setup's steps as the kit's Steps show them. */
export const stepsOf = (s: DestSetup): Step[] =>
  s.steps.map((x) => ({
    title: x.label,
    status: x.state === 'done' ? 'done' : x.state === 'failed' ? 'failed' : x.state === 'skipped' ? 'skipped' : 'current',
    ...(x.detail !== undefined && { detail: x.detail }),
  }));

type Phase = { readonly at: 'pick' } | { readonly at: 'fill' } | { readonly at: 'saving' } | { readonly at: 'setup'; readonly steps: Step[]; readonly failed: boolean };

export function AddDestination(props: {
  readonly client: PluginClient;
  /** the names taken (a new one must differ) */
  readonly taken: readonly string[];
  readonly onClose: () => void;
  /** a destination was saved (its setup may have stopped): the list asks again */
  readonly onSaved: () => void;
}): JSX.Element {
  const c = props.client;
  const shell = useShell();
  const peer = c.home as PeerId;
  const [list] = createResource(() => c.run(providers, { peer }).then((r) => orderProviders(r.providers)));
  const [picked, setPicked] = createSignal<ProviderView | undefined>(undefined);
  const [name, setName] = createSignal('');
  const [values, setValues] = createSignal<Record<string, string>>({});
  const [phase, setPhase] = createSignal<Phase>({ at: 'pick' });
  const [error, setError] = createSignal<string | undefined>(undefined);
  const fields = createMemo(() => {
    const p = picked();
    return p ? shownFields(p) : [];
  });
  const problem = (): string | undefined => {
    const why = nameProblem(name(), props.taken);
    return why ? t(`sandbox.add.name.${why}`, { name: name() }) : undefined;
  };
  const ready = (): boolean => !problem() && missingFields(fields(), values()).length === 0;

  const pick = (id: string): void => {
    const p = list()?.find((x) => x.id === id);
    if (!p) return;
    setPicked(p);
    setName(freeName(p.id, props.taken));
    setValues(startValues(p));
    setError(undefined);
    setPhase({ at: 'fill' });
  };
  const setValue = (k: string, v: string): void => void setValues((all) => ({ ...all, [k]: v }));
  // back to the tiles with none picked: picking the same one again opens its form again (a radio that's already on
  // fires no change), and what was typed for it, keys too, goes
  const back = (): void => {
    setPicked(undefined);
    setValues({});
    setError(undefined);
    setPhase({ at: 'pick' });
  };

  const setup = (n: string): void => {
    setPhase({ at: 'setup', steps: [{ title: t('sandbox.dest.busy.setup'), status: 'current' }], failed: false });
    void c.run(destSetup, { peer, name: n }).then(
      (s) => {
        const steps = stepsOf(s);
        setPhase({ at: 'setup', steps, failed: steps.some((x) => x.status === 'failed') });
        props.onSaved();
      },
      (e: unknown) => {
        // the step says it stopped and why (not "Setting up…" with a failed mark)
        setPhase({ at: 'setup', steps: [{ title: t('sandbox.add.setupStep'), status: 'failed', detail: errorText(e) }], failed: true });
        props.onSaved();
      },
    );
  };
  const save = (): void => {
    const p = picked();
    if (!p || !ready()) return;
    const n = name();
    setError(undefined);
    setPhase({ at: 'saving' });
    void c.run(destAdd, { peer, name: n, provider: p.id, config: configOf(fields(), values()), secrets: secretsOf(fields(), values()) }).then(
      () => {
        // the keys typed are in this computer's secrets now: never kept in the dialog past this
        setValues((all) => Object.fromEntries(Object.entries(all).filter(([k]) => !fields().some((f) => f.secret && f.key === k))));
        props.onSaved();
        setup(n);
      },
      (e: unknown) => {
        setError(errorText(e));
        setPhase({ at: 'fill' });
      },
    );
  };

  const step = (): number => (phase().at === 'pick' ? 1 : phase().at === 'setup' ? 3 : 2);
  const footer = (): JSX.Element => (
    <Inline gap="3" justify="end">
      <Switch>
        <Match when={phase().at === 'pick'}>
          <Button variant="ghost" size="sm" onClick={props.onClose}>
            {t('sandbox.add.cancel')}
          </Button>
        </Match>
        <Match when={phase().at === 'fill' || phase().at === 'saving'}>
          <Button variant="ghost" size="sm" disabled={phase().at === 'saving'} onClick={back} part="sandbox.add.back">
            {t('sandbox.add.back')}
          </Button>
          <Button variant="primary" size="sm" loading={phase().at === 'saving'} disabled={!ready()} onClick={save} part="sandbox.add.go">
            {t('sandbox.add.go')}
          </Button>
        </Match>
        <Match when={phase().at === 'setup'}>
          <Show when={(phase() as { failed?: boolean }).failed}>
            <Button variant="ghost" size="sm" onClick={() => setup(name())} part="sandbox.add.retry">
              {t('sandbox.add.retry')}
            </Button>
          </Show>
          <Button
            variant="primary"
            size="sm"
            loading={(phase() as { steps?: Step[] }).steps?.some((x) => x.status === 'current') ?? false}
            onClick={props.onClose}
            part="sandbox.add.done"
          >
            {t('sandbox.add.done')}
          </Button>
        </Match>
      </Switch>
    </Inline>
  );

  return (
    <Dialog
      open
      size="md"
      part="sandbox.add"
      title={t('sandbox.add.title')}
      description={t('sandbox.add.step', { n: step(), of: 3 })}
      onOpenChange={(o) => {
        if (!o) props.onClose();
      }}
      footer={footer()}
    >
      <Switch>
        <Match when={phase().at === 'pick'}>
          <Switch
            fallback={
              <Stack gap="2" part="sandbox.add.loading">
                <Text tone="muted" size="sm">
                  {t('sandbox.add.loading')}
                </Text>
                <Skeleton shape="block" width="full" />
              </Stack>
            }
          >
            <Match when={list.error as unknown}>
              <Callout tone="bad" title={t('sandbox.add.failed')} part="sandbox.add.error">
                {errorText(list.error)}
              </Callout>
            </Match>
            <Match when={list()?.length === 0}>
              <Text as="p" tone="muted" part="sandbox.add.none">
                {t('sandbox.add.none')}
              </Text>
            </Match>
            <Match when={list()}>
              {(ps) => (
                <ChoiceTiles
                  part="sandbox.add.providers"
                  label={t('sandbox.add.providers')}
                  value={picked()?.id}
                  onChange={pick}
                  options={ps().map((p) => ({
                    value: p.id,
                    label: p.label,
                    hint: p.detected?.found ? t('sandbox.add.found', { what: p.detected.found }) : t(p.local ? 'sandbox.add.local' : 'sandbox.add.cloud'),
                  }))}
                />
              )}
            </Match>
          </Switch>
        </Match>
        <Match when={phase().at === 'fill' || phase().at === 'saving'}>
          <Stack gap="3" part="sandbox.add.form">
            <Text size="sm" tone="muted">
              {picked()?.label ?? ''}
              {picked()?.detected?.found ? ` · ${t('sandbox.add.found', { what: picked()?.detected?.found ?? '' })}` : ''}
            </Text>
            <Field label={t('sandbox.add.name')} hint={t('sandbox.add.name.hint', { name: name() || '…' })} {...(problem() !== undefined && { error: problem() ?? '' })}>
              <Input value={name()} onInput={(v) => setName(v.toLowerCase())} aria-label={t('sandbox.add.name')} />
            </Field>
            <For each={fields()}>
              {(f) => (
                <Field
                  label={f.optional ? `${f.label} · ${t('sandbox.add.optional')}` : f.label}
                  {...((f.secret || f.help) && { hint: f.secret ? t('sandbox.add.secret') : (f.help ?? '') })}
                >
                  <Input
                    type={f.secret ? 'password' : 'text'}
                    value={values()[f.key] ?? ''}
                    onInput={(v) => setValue(f.key, v)}
                    aria-label={f.label}
                    {...(f.default !== undefined && !f.secret && { placeholder: f.default })}
                    onKeyDown={(e) => e.key === 'Enter' && save()}
                  />
                </Field>
              )}
            </For>
            {/* where to make a key, for a provider that takes one (Docker Sandboxes has none to make) */}
            <Show when={fields().some((f) => f.secret) && picked()?.tokenUrl}>
              {(url) => (
                <Inline gap="2">
                  <Button size="sm" variant="secondary" icon="external" onClick={() => void shell.platform.openExternal(url())} part="sandbox.add.key">
                    {t('sandbox.add.getKey')}
                  </Button>
                  <Show when={(picked()?.scopes ?? []).length > 0}>
                    <Text size="sm" tone="muted" truncate>
                      {t('sandbox.add.scopes', { scopes: (picked()?.scopes ?? []).join(', ') })}
                    </Text>
                  </Show>
                </Inline>
              )}
            </Show>
            <Show when={error()}>
              {(why) => (
                <Callout tone="bad" title={t('sandbox.add.failed')} part="sandbox.add.error">
                  {why()}
                </Callout>
              )}
            </Show>
          </Stack>
        </Match>
        <Match when={phase().at === 'setup'}>
          <Stack gap="3" part="sandbox.add.setup">
            <Text size="sm" tone="muted">
              {`${name()} · ${picked()?.label ?? ''}`}
            </Text>
            <Steps part="sandbox.add.steps" items={(phase() as { steps: Step[] }).steps} />
            <Show when={(phase() as { failed?: boolean }).failed}>
              {/* why it stopped is on its step, above: said once */}
              <Callout tone="bad" title={t('sandbox.add.setupFailed')} part="sandbox.add.setupError" />
            </Show>
          </Stack>
        </Match>
      </Switch>
    </Dialog>
  );
}
