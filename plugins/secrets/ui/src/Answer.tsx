// Answering an agent's secret request (ADR-0190, mock B): a bare dialog, its head the secret's NAME and the switch
// between *Type it* and *1Password*. *Type it*: the reason in the agent's words, a hidden field, Provide (the value goes
// to wisp once, as a `secret` command: never kept by this client). *1Password*: vault → item → field in three columns
// edge to edge (on a phone, one list at a time with a way back), the picked field's reference in the foot bar beside
// Provide. The picker only ever holds labels and references: `op` reads the value on the server.
// Settings → Secrets' *Add secret* is the same dialog (`add`): a Name field first, then a typed value (`secrets.set`) or
// a 1Password field (`secrets.setRef`, its tab only while 1Password is ready).

import { Show, createResource, createSignal, onMount, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import {
  Box,
  Button,
  IconButton,
  Inline,
  Input,
  PickColumns,
  PickPanel,
  Stack,
  Tabs,
  Text,
  type PickColumn,
} from '@wisp/ui';
import { bump } from './changed.ts';
import { listFields, listItems, listVaults, provide, setRef, setSecret } from './commands.ts';
import { t } from './i18n.ts';
import type { Field, Item, Vault } from './types.ts';
import type { AnswerParams } from './views.ts';
import './i18n/lazy.ts';

const MIN = 8;
/** what `${secret:NAME}` may name (the host's `user_name`) */
const NAME = /^[A-Za-z0-9_-]{1,64}$/;
const narrow = (): boolean => globalThis.matchMedia?.('(max-width: 640px)').matches === true;

/** vault → item → field, as PickColumns lists them; the picked field's reference for the foot bar. */
function usePicker(
  c: PluginClient,
  peer: never,
): {
  columns: () => PickColumn[];
  field: () => Field | undefined;
  item: () => string;
  back: (() => void) | undefined;
  backLabel: () => string;
} {
  const [vault, setVault] = createSignal<Vault>();
  const [item, setItem] = createSignal<Item>();
  const [field, setField] = createSignal<Field>();
  const [vaults] = createResource(() => c.run(listVaults, { peer }).catch(() => [] as Vault[]));
  const [items] = createResource(vault, (v) => c.run(listItems, { peer, vault: v.name }).catch(() => [] as Item[]));
  const [fields] = createResource(
    () => (vault() && item() ? { v: vault()?.name ?? '', i: item()?.id ?? '' } : undefined),
    (w) => c.run(listFields, { peer, vault: w.v, item: w.i }).catch(() => [] as Field[]),
  );
  const none = t('secrets.picker.none');
  const all = (): PickColumn[] => [
    {
      title: t('secrets.picker.vaults'),
      items: vaults()?.map((v) => ({
        value: v.id,
        label: v.name,
        more: narrow(),
      })),
      picked: vault()?.id,
      onPick: (id) => (setVault(vaults()?.find((v) => v.id === id)), setItem(), setField()),
      empty: none,
    },
    {
      title: t('secrets.picker.items'),
      items: vault() ? items()?.map((i) => ({ value: i.id, label: i.title, more: narrow() })) : [],
      picked: item()?.id,
      onPick: (id) => (setItem(items()?.find((i) => i.id === id)), setField()),
      ...(vault() && { empty: none }),
    },
    {
      title: t('secrets.picker.fields'),
      items: item()
        ? fields()?.map((f) => ({
            value: f.reference,
            label: f.label,
            hint: f.reference,
          }))
        : [],
      picked: field()?.reference,
      onPick: (r) => setField(fields()?.find((f) => f.reference === r)),
      ...(item() && { empty: none }),
    },
  ];
  // a phone shows the deepest list picked so far; Back climbs one
  const step = (): number => (item() ? 2 : vault() ? 1 : 0);
  return {
    columns: () => (narrow() ? [all()[step()] as PickColumn] : all()),
    field,
    item: () => `${item()?.title ?? ''} (${vault()?.name ?? ''})`,
    get back() {
      return narrow() && step() > 0 ? () => void (item() ? (setItem(), setField()) : setVault()) : undefined;
    },
    backLabel: () => (item() ? (vault()?.name ?? '') : t('secrets.picker.vaults')),
  };
}

export default function Answer(props: { readonly client: PluginClient; readonly params: AnswerParams }): JSX.Element {
  const c = props.client;
  const peer = props.params.peer as never;
  const [tab, setTab] = createSignal('type');
  const [value, setValue] = createSignal('');
  const [name, setName] = createSignal('');
  const [busy, setBusy] = createSignal(false);
  const add = props.params.add === true;
  const named = (): boolean => NAME.test(name().trim());
  const badName = (): boolean => name().trim() !== '' && !named();
  const close = (): void => c.navigate({ t: 'closeOverlay' });
  const pick = usePicker(c, peer);
  // the dialog focuses its first control (the tabs) as it opens: the field is what a person types into, so it takes
  // focus once that's done
  let input: HTMLInputElement | undefined;
  onMount(() => requestAnimationFrame(() => input?.focus()));
  const send = (a: { value?: string; reference?: string; item?: string }): void => {
    setBusy(true);
    const n = name().trim();
    const run: Promise<unknown> = !add
      ? c.run(provide, { peer, id: props.params.id, ...a })
      : a.reference !== undefined
        ? c.run(setRef, { peer, name: n, reference: a.reference })
        : c.run(setSecret, { peer, name: n, value: a.value ?? '' });
    void run
      .then(() => {
        setValue('');
        if (add) bump();
        close();
      })
      .catch(() => {})
      .finally(() => setBusy(false));
  };
  // an agent's value is hidden in its output, so it must be long enough to hide; a named one just has to be there
  const min = add ? 1 : MIN;
  const ready = (): boolean => value().length >= min && (!add || named());
  const typed = (): void => {
    if (ready()) send({ value: value() });
  };
  const short = (): boolean => !add && value().length > 0 && value().length < MIN;
  // made for each place it shows (the typed tab, the 1Password foot): one DOM node can't sit in both
  const nameField = (): JSX.Element => (
    <Input
      part="secrets.add.name"
      mono
      ref={(el) => (input = el)}
      autocomplete="off"
      spellcheck={false}
      aria-label={t('secrets.add.name')}
      placeholder={t('secrets.add.namePlaceholder')}
      value={name()}
      onInput={setName}
      invalid={badName()}
    />
  );
  const tools = (
    <Inline gap="2" align="center">
      <Show when={!add || props.params.op}>
      <Tabs
        part="secrets.answer.tabs"
        variant="seg"
        aria-label={t('secrets.answer.how')}
        value={tab()}
        onChange={setTab}
        items={[
          { value: 'type', label: t('secrets.answer.type') },
          { value: 'op', label: t('secrets.answer.op') },
        ]}
      />
      </Show>
      {/* a phone shows it as a page of its own: its way out (a desktop closes it with Escape or outside) */}
      <Show when={narrow()}>
        <IconButton icon="x" label={t('secrets.answer.cancel')} variant="ghost" size="sm" onClick={close} />
      </Show>
    </Inline>
  );
  const opFoot = (
    <>
      <Show when={add}>
        <Box grow>{nameField()}</Box>
      </Show>
      <Box grow>
        <Text size="sm" mono tone={pick.field() ? 'ink' : 'muted'} truncate>
          {pick.field()?.reference ?? t('secrets.picker.pick')}
        </Text>
      </Box>
      <Button
        part="secrets.provide"
        variant="primary"
        size="sm"
        disabled={!pick.field() || (add && !named())}
        loading={busy()}
        onClick={() => {
          const f = pick.field();
          if (f) send({ reference: f.reference, item: pick.item() });
        }}
      >
        {t(add ? 'secrets.add.button' : 'secrets.answer.provide')}
      </Button>
    </>
  );
  return (
    <PickPanel
      part="secrets.answer.dialog"
      title={add ? t('secrets.add.title') : props.params.name}
      tools={tools}
      flush={tab() === 'op'}
      {...(tab() === 'op' && { foot: opFoot })}
    >
      <Show
        when={tab() === 'type'}
        fallback={
          <>
            <Show when={pick.back}>
              {(back) => (
                <Inline>
                  <Button variant="ghost" size="sm" icon="back" onClick={() => back()()}>
                    {pick.backLabel()}
                  </Button>
                </Inline>
              )}
            </Show>
            <PickColumns part="secrets.picker" label={t('secrets.answer.op')} columns={pick.columns()} />
          </>
        }
      >
        <Stack gap="4">
          <Show when={add}>{nameField()}</Show>
          <Show when={props.params.reason}>
            <Text>“{props.params.reason}”</Text>
          </Show>
          <Input
            type="password"
            mono
            ref={(el) => (add ? undefined : (input = el))}
            autocomplete="off"
            spellcheck={false}
            aria-label={add ? t('secrets.add.value') : props.params.name}
            placeholder={t('secrets.answer.placeholder')}
            value={value()}
            onInput={setValue}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.isComposing) {
                e.preventDefault();
                typed();
              }
            }}
          />
          <Inline gap="3" align="center">
            <Box grow>
              <Text size="sm" tone={short() || badName() ? 'bad' : 'muted'}>
                {badName() ? t('secrets.add.badName') : short() ? t('secrets.answer.short', { min: MIN }) : t(add ? 'secrets.add.kept' : 'secrets.answer.only')}
              </Text>
            </Box>
            <Button
              part="secrets.provide"
              variant="primary"
              size="sm"
              disabled={!ready()}
              loading={busy()}
              onClick={typed}
            >
              {t(add ? 'secrets.add.button' : 'secrets.answer.provide')}
            </Button>
          </Inline>
        </Stack>
      </Show>
    </PickPanel>
  );
}
