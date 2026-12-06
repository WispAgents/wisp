// Answering an agent's secret request (ADR-0182, mock B): two tabs. *Type it*: the reason in the agent's words, a
// hidden field, Provide (the value goes to wisp once, as a `secret` command: never kept by this client). *1Password*:
// vault → item → field in three columns (on a phone, one list at a time with a way back), the picked field's
// reference under them, Provide. The picker only ever holds labels and references: `op` reads the value on the server.

import { For, Show, createResource, createSignal, onMount, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { Box, Button, Grid, Inline, Input, Skeleton, Stack, Tabs, Text } from '@wisp/ui';
import { listFields, listItems, listVaults, provide } from './commands.ts';
import { t } from './i18n.ts';
import type { Field, Item, Vault } from './types.ts';
import type { AnswerParams } from './views.ts';
import './i18n/lazy.ts';

const MIN = 8;
const narrow = (): boolean => globalThis.matchMedia?.('(max-width: 640px)').matches === true;

function Column<T>(props: {
  readonly title: string;
  readonly items: readonly T[] | undefined;
  readonly label: (x: T) => string;
  readonly hint?: (x: T) => string;
  readonly picked: (x: T) => boolean;
  readonly pick: (x: T) => void;
  readonly empty: string;
}): JSX.Element {
  return (
    <Stack gap="1" part="secrets.picker.column">
      <Text size="xs" tone="muted" weight="medium" nowrap>
        {props.title}
      </Text>
      <Show when={props.items} fallback={<Skeleton shape="block" label={props.title} />}>
        {(items) => (
          <For each={items()} fallback={<Text size="sm" tone="muted">{props.empty}</Text>}>
            {(x) => (
              <Button variant="ghost" size="sm" fill align="start" pressed={props.picked(x)} {...(narrow() && { iconEnd: 'chevron' as const })} {...(props.hint && { title: props.hint(x) })} onClick={() => props.pick(x)}>
                {props.label(x)}
              </Button>
            )}
          </For>
        )}
      </Show>
    </Stack>
  );
}

function Picker(props: { readonly client: PluginClient; readonly peer: string; readonly busy: boolean; readonly give: (reference: string, item: string) => void }): JSX.Element {
  const c = props.client;
  const peer = props.peer as never;
  const [vault, setVault] = createSignal<Vault>();
  const [item, setItem] = createSignal<Item>();
  const [field, setField] = createSignal<Field>();
  const [vaults] = createResource(() => c.run(listVaults, { peer }).catch(() => [] as Vault[]));
  const [items] = createResource(vault, (v) => c.run(listItems, { peer, vault: v.name }).catch(() => [] as Item[]));
  const [fields] = createResource(
    () => (vault() && item() ? { v: vault()?.name ?? '', i: item()?.id ?? '' } : undefined),
    (w) => c.run(listFields, { peer, vault: w.v, item: w.i }).catch(() => [] as Field[]),
  );
  // a phone shows the deepest list picked so far; Back climbs one
  const step = (): 'vaults' | 'items' | 'fields' => (item() ? 'fields' : vault() ? 'items' : 'vaults');
  const back = (): void => void (item() ? (setItem(), setField()) : setVault());
  const vaultCol = (): JSX.Element => (
    <Column title={t('secrets.picker.vaults')} items={vaults()} label={(v) => v.name} picked={(v) => vault()?.id === v.id} pick={(v) => (setVault(v), setItem(), setField())} empty={t('secrets.picker.none')} />
  );
  const itemCol = (): JSX.Element => (
    <Column title={t('secrets.picker.items')} items={vault() ? items() : []} label={(i) => i.title} picked={(i) => item()?.id === i.id} pick={(i) => (setItem(i), setField())} empty={vault() ? t('secrets.picker.none') : ''} />
  );
  const fieldCol = (): JSX.Element => (
    <Column
      title={t('secrets.picker.fields')}
      items={item() ? fields() : []}
      label={(f) => f.label}
      hint={(f) => f.reference}
      picked={(f) => field()?.reference === f.reference}
      pick={setField}
      empty={item() ? t('secrets.picker.none') : ''}
    />
  );
  return (
    <Stack gap="3" part="secrets.picker">
      <Show
        when={narrow()}
        fallback={
          <Grid columns={3} gap="3">
            {vaultCol()}
            {itemCol()}
            {fieldCol()}
          </Grid>
        }
      >
        <Show when={step() !== 'vaults'}>
          <Inline>
            <Button variant="ghost" size="sm" icon="back" onClick={back}>
              {step() === 'fields' ? (item()?.title ?? '') : (vault()?.name ?? '')}
            </Button>
          </Inline>
        </Show>
        {step() === 'vaults' ? vaultCol() : step() === 'items' ? itemCol() : fieldCol()}
      </Show>
      <Inline gap="2" align="center">
        <Box grow>
          <Text size="sm" mono tone={field() ? 'ink' : 'muted'} truncate>
            {field()?.reference ?? t('secrets.picker.pick')}
          </Text>
        </Box>
        <Button part="secrets.provide" variant="primary" size="sm" disabled={!field()} loading={props.busy} onClick={() => {
          const f = field();
          if (f) props.give(f.reference, `${item()?.title ?? ''} (${vault()?.name ?? ''})`);
        }}>
          {t('secrets.answer.provide')}
        </Button>
      </Inline>
    </Stack>
  );
}

export default function Answer(props: { readonly client: PluginClient; readonly params: AnswerParams }): JSX.Element {
  const c = props.client;
  const [tab, setTab] = createSignal('type');
  const [value, setValue] = createSignal('');
  const [busy, setBusy] = createSignal(false);
  const close = (): void => c.navigate({ t: 'closeOverlay' });
  // the dialog focuses its first control (the tabs) as it opens: the field is what a person types into, so it takes
  // focus once that's done
  let field: HTMLInputElement | undefined;
  onMount(() => requestAnimationFrame(() => field?.focus()));
  const send = (a: { value?: string; reference?: string; item?: string }): void => {
    setBusy(true);
    void c
      .run(provide, { peer: props.params.peer as never, id: props.params.id, ...a })
      .then(() => {
        setValue('');
        close();
      })
      .catch(() => {})
      .finally(() => setBusy(false));
  };
  const typed = (): void => {
    if (value().length >= MIN) send({ value: value() });
  };
  return (
    <Stack gap="3" part="secrets.answer.dialog">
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
      <Show when={props.params.reason}>
        <Text size="sm">“{props.params.reason}”</Text>
      </Show>
      <Show when={tab() === 'type'} fallback={<Picker client={c} peer={props.params.peer} busy={busy()} give={(reference, item) => send({ reference, item })} />}>
        <Input
          type="password"
          mono
          ref={(el) => (field = el)}
          autocomplete="off"
          spellcheck={false}
          aria-label={props.params.name}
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
        <Inline gap="2" align="center">
          <Box grow>
            <Text size="sm" tone={value().length > 0 && value().length < MIN ? 'bad' : 'muted'}>
              {value().length > 0 && value().length < MIN ? t('secrets.answer.short', { min: MIN }) : t('secrets.answer.only')}
            </Text>
          </Box>
          <Button variant="ghost" size="sm" onClick={close}>
            {t('secrets.answer.cancel')}
          </Button>
          <Button part="secrets.provide" variant="primary" size="sm" disabled={value().length < MIN} loading={busy()} onClick={typed}>
            {t('secrets.answer.provide')}
          </Button>
        </Inline>
      </Show>
    </Stack>
  );
}
