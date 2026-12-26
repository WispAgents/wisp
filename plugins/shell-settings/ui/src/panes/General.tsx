// Settings → General (v1 settings.js 'general'): where files open, where a task opens in its harness, and how
// tasks start. Every row is another plugin's setting, read from its `setting` row and written with
// `settings.set` (instant, rolled back with a toast on a refusal); a row a plugin locked says so.
// "Open tasks in" shows only with two terminals or more, and its command field only for Custom.

import { Slot, useShell } from '@wisp/shell';
import { Show, createMemo, createResource, type JSX } from 'solid-js';
import { defineCommand, type PluginClient } from '@wisp/client';
import { Input, SelectSetting, SettingsGroup, SettingsRow, SwitchSetting, useSignal, type SelectOption, Kbd, ChoiceSetting } from '@wisp/ui';
import { t, type Key } from '../i18n.ts';
import { fromRow, onOff, text } from '../source.ts';
import { EDITORS, HARNESS_KIND, KEYS, REVIEW_HARNESSES, TERMINAL_KIND, type Harness, type TerminalApp } from '../types.ts';
import '../i18n/lazy.ts';

const locked = (by: string): string => t('shell-settings.locked', { by });

/** v1 REVIEW_CHOICES: Off, Another harness, then each review harness that's here (or already picked). */
export function reviewChoices(harnesses: readonly Harness[], picked: string): SelectOption[] {
  const named = REVIEW_HARNESSES.filter((id) => harnesses.some((h) => h.id === id && h.available) || picked === id);
  return [
    { value: 'off', label: t('shell-settings.review.off') },
    { value: 'other', label: t('shell-settings.review.other') },
    ...named.map((id) => ({ value: id, label: harnesses.find((h) => h.id === id)?.name ?? id })),
  ];
}

function OnOffRow(props: { readonly client: PluginClient; readonly k: string; readonly dflt: boolean; readonly title: Key; readonly hint: Key; readonly keys?: readonly string[] }): JSX.Element {
  // a hint that ends on its key (v1: "… with its Transcript button or <kbd>V</kbd>"); no keys on a touch screen (the kit hides kbd)
  const hint = (): JSX.Element =>
    props.keys ? (
      <>
        {t(props.hint)} <Kbd keys={props.keys} inline />
      </>
    ) : (
      t(props.hint)
    );
  return <SwitchSetting title={t(props.title)} description={hint()} source={onOff(fromRow(props.client, props.k), props.dflt, props.k)} locked={locked} />;
}

/** wisp.terminal's list for this computer (v1 config.terminals): In wisp, the terminal apps found, Custom. */
const terminalApps = defineCommand<{ peer: string }, { terminals: TerminalApp[]; defaultTerminal: string }>({
  id: 'terminal.apps',
  owner: (a) => a.peer,
  wire: () => ({}),
  optimistic: 'none',
  pending: 'the Take over in list',
});

function TakeOver(props: { readonly client: PluginClient }): JSX.Element {
  const rows = useSignal(props.client.entities.list<TerminalApp>(TERMINAL_KIND));
  const [asked] = createResource(() =>
    props.client.run(terminalApps, { peer: props.client.home }).then(
      (r) => r.terminals,
      () => [] as TerminalApp[],
    ),
  );
  const apps = (): readonly TerminalApp[] => (rows().length > 0 ? rows() : (asked() ?? []));
  const terminal = text(fromRow(props.client, KEYS.terminal), 'wisp');
  const current = useSignal(terminal.value);
  const command = fromRow(props.client, KEYS.terminalCommand, '');
  const commandValue = useSignal(command.value);
  return (
    <Show when={apps().length > 1}>
      <SelectSetting
        title={t('shell-settings.terminal')}
        description={t('shell-settings.terminal.hint')}
        source={terminal}
        locked={locked}
        items={apps().map((a) => ({ value: a.id, label: a.label }))}
      />
      <Show when={current() === 'custom'}>
        <SettingsRow
          settingKey={KEYS.terminalCommand}
          title={t('shell-settings.terminal-command')}
          description={t('shell-settings.terminal-command.hint')}
          wideControl
          control={
            <Input
              mono
              spellcheck={false}
              aria-label={t('shell-settings.terminal-command')}
              value={typeof commandValue() === 'string' ? (commandValue() as string) : ''}
              placeholder={t('shell-settings.terminal-command.placeholder')}
              onChange={(v) => command.set(v.trim())}
            />
          }
        />
      </Show>
    </Show>
  );
}

function Review(props: { readonly client: PluginClient }): JSX.Element {
  const review = text(fromRow(props.client, KEYS.review), 'off');
  const picked = useSignal(review.value);
  const harnesses = useSignal(props.client.entities.list<Harness>(HARNESS_KIND));
  const items = createMemo(() => reviewChoices(harnesses() as readonly Harness[], picked()));
  return <SelectSetting part="settings.review" title={t('shell-settings.review')} description={t('shell-settings.review.hint')} source={review} locked={locked} items={items()} />;
}

/** runtime.agents' answer, as much of it as Voice's Cleaned by needs */
interface VoiceOffer {
  readonly id: string;
  readonly name: string;
  readonly available: boolean;
  readonly signedIn?: boolean | null;
  readonly models: readonly { readonly id: string; readonly label: string }[];
}
const agentsOf = defineCommand<{ peer: string }, VoiceOffer[]>({ id: 'runtime.agents', owner: (a) => a.peer, wire: () => ({}), optimistic: 'none', pending: 'the harness list' });

/** Cleaned by: automatic (the first signed-in harness on its fastest model), off, or a harness and model that's here. */
export function voiceChoices(offers: readonly VoiceOffer[], picked: string): SelectOption[] {
  const items: SelectOption[] = [
    { value: '', label: t('shell-settings.voice.clean.auto') },
    { value: 'off', label: t('shell-settings.voice.clean.off') },
  ];
  for (const o of offers.filter((x) => x.available && x.signedIn !== false))
    for (const m of o.models) items.push({ value: m.id ? `${o.id}:${m.id}` : o.id, label: `${o.name} · ${m.label}` });
  if (picked && !items.some((i) => i.value === picked)) items.push({ value: picked, label: picked });
  return items;
}

/** Voice (ADR-0209): the mic left of Send, this device's; and who cleans what was said. Where the page can't hear
 *  (no speech recognizer: Firefox), the switch says so and stays off. The Android app always has its mic (v1). */
function Voice(props: { readonly client: PluginClient }): JSX.Element {
  const shell = useShell();
  // a recognizer of its own, or a mic it can stream to wisp's voice (ADR-0220)
  const stream = typeof globalThis.navigator?.mediaDevices?.getUserMedia === 'function';
  const can = shell.platform.dictation !== undefined || stream;
  // the app's own recognizer (the Android app's): its mic always shows (v1), so only Cleaned by is asked
  const native = shell.platform.dictation?.native === true;
  const voiceOn = useSignal(shell.client.settings.get('shell.voice'));
  const cleanBy = useSignal(shell.client.settings.get('shell.voice.cleanBy'));
  const engine = useSignal(shell.client.settings.get('shell.voice.engine'));
  const heardBy = (): string => (String(engine() ?? '') === 'device' ? 'device' : '');
  const on = (): boolean => native || voiceOn() === true;
  const by = (): string => String(cleanBy() ?? '');
  const [offers] = createResource(on, () => props.client.run(agentsOf, { peer: props.client.home }).catch(() => [] as VoiceOffer[]));
  return (
    <>
      <Show when={!native}>
        <SwitchSetting
          part="settings.voice"
          title={t('shell-settings.voice')}
          description={t(can ? 'shell-settings.voice.hint' : 'shell-settings.voice.none')}
          source={{ value: () => can && voiceOn() === true, set: (v: boolean) => void shell.client.settings.set('shell.voice', v).catch(() => undefined), key: 'shell.voice' }}
          locked={locked}
          {...(!can && { disabled: true })}
        />
      </Show>
      <Show when={can && on() && stream && shell.platform.dictation !== undefined}>
        <SelectSetting
          part="settings.voiceEngine"
          title={t('shell-settings.voice.engine')}
          description={t('shell-settings.voice.engine.hint')}
          source={{ value: heardBy, set: (v: string) => void shell.client.settings.set('shell.voice.engine', v).catch(() => undefined), key: 'shell.voice.engine' }}
          locked={locked}
          items={[
            { value: '', label: t('shell-settings.voice.engine.wisp') },
            { value: 'device', label: t('shell-settings.voice.engine.device') },
          ]}
        />
      </Show>
      <Show when={can && on()}>
        <SelectSetting
          part="settings.voiceClean"
          title={t('shell-settings.voice.clean')}
          description={t('shell-settings.voice.clean.hint')}
          source={{ value: by, set: (v: string) => void shell.client.settings.set('shell.voice.cleanBy', v).catch(() => undefined), key: 'shell.voice.cleanBy' }}
          locked={locked}
          items={voiceChoices(offers() ?? [], by())}
        />
      </Show>
    </>
  );
}

/** Merge risk (wisp.risk, ADR-0143): off by default; Another harness, or one that's here, judges each open PR. */
function Risk(props: { readonly client: PluginClient }): JSX.Element {
  const risk = text(fromRow(props.client, KEYS.risk), 'off');
  const picked = useSignal(risk.value);
  const harnesses = useSignal(props.client.entities.list<Harness>(HARNESS_KIND));
  const items = createMemo(() => reviewChoices(harnesses() as readonly Harness[], picked()));
  return <SelectSetting part="settings.risk" title={t('shell-settings.risk')} description={t('shell-settings.risk.hint')} source={risk} locked={locked} items={items()} />;
}

export default function General(props: { readonly client: PluginClient }): JSX.Element {
  const shell = useShell();
  // plain words: t() reads no signal, so there's nothing to follow
  const editors = EDITORS.map((v) => ({ value: v, label: t(`shell-settings.editor.${v}`) }));
  return (
    <>
      <SettingsGroup part="settings.general.open">
        <SelectSetting title={t('shell-settings.editor')} description={t('shell-settings.editor.hint')} source={text(fromRow(props.client, KEYS.editor), 'vscode')} locked={locked} items={editors} />
        <TakeOver client={props.client} />
      </SettingsGroup>
      <SettingsGroup part="settings.general.answers">
        <OnOffRow client={props.client} k={KEYS.tui} dflt={false} title="shell-settings.tui" hint="shell-settings.tui.hint" />
        <OnOffRow client={props.client} k={KEYS.blocks} dflt title="shell-settings.blocks" hint="shell-settings.blocks.hint" />
      </SettingsGroup>
      <SettingsGroup part="settings.general.tasks">
        <OnOffRow client={props.client} k={KEYS.worktree} dflt title="shell-settings.worktree" hint="shell-settings.worktree.hint" />
        <Review client={props.client} />
        <Risk client={props.client} />
        <OnOffRow client={props.client} k={KEYS.fixConflicts} dflt={false} title="shell-settings.fix-conflicts" hint="shell-settings.fix-conflicts.hint" />
        <OnOffRow client={props.client} k={KEYS.readTimes} dflt title="shell-settings.read-times" hint="shell-settings.read-times.hint" />
        <OnOffRow client={props.client} k={KEYS.watch} dflt title="shell-settings.watch" hint="shell-settings.watch.hint" />
        <OnOffRow client={props.client} k={KEYS.keepRunning} dflt={true} title="shell-settings.keep-running" hint="shell-settings.keep-running.hint" />
        <OnOffRow client={props.client} k={KEYS.nameTasks} dflt={true} title="shell-settings.name-tasks" hint="shell-settings.name-tasks.hint" />
        <OnOffRow client={props.client} k={KEYS.contextPeek} dflt={true} title="shell-settings.context-peek" hint="shell-settings.context-peek.hint" />
        <OnOffRow client={props.client} k={KEYS.makeAhead} dflt={false} title="shell-settings.make-ahead" hint="shell-settings.make-ahead.hint" />
        <OnOffRow client={props.client} k={KEYS.rewind} dflt={false} title="shell-settings.rewind" hint="shell-settings.rewind.hint" />
        <OnOffRow client={props.client} k={KEYS.taskMessages} dflt={false} title="shell-settings.task-messages" hint="shell-settings.task-messages.hint" />
        {/* other plugins' switches for how tasks run (wisp.threads' Check compactions), where v1 had them */}
        <Slot input="shell.settings:tasks" layout="contents" />
        <OnOffRow client={props.client} k={KEYS.apps} dflt title="shell-settings.apps" hint="shell-settings.apps.hint" />
      </SettingsGroup>
      <SettingsGroup part="settings.general.crew">
        {/* v1 kept Theme here, above Crew tint (Appearance has it too) */}
        <ChoiceSetting
          fieldset
          title={t('shell-settings.theme')}
          description={t('shell-settings.theme.hint')}
          source={{ value: () => shell.theme.pref(), set: (v: string) => void shell.theme.set(v as never) }}
          items={[
            { value: 'system', label: t('shell-settings.theme.system'), icon: 'laptop' },
            { value: 'light', label: t('shell-settings.theme.light'), icon: 'sun' },
            { value: 'dark', label: t('shell-settings.theme.dark'), icon: 'moon' },
          ]}
        />
        {/* the phone apps' page transitions (ADR-0165): only a phone moves its pages, so only a phone shows the switch */}
        <Show when={shell.platform.phone}>
          <SwitchSetting
            part="settings.motion"
            title={t('shell-settings.motion')}
            description={t('shell-settings.motion.hint')}
            source={{ value: () => shell.client.settings.get('shell.motion.pages')() === true, set: (on: boolean) => void shell.client.settings.set('shell.motion.pages', on).catch(() => undefined) }}
            locked={locked}
          />
        </Show>
        <OnOffRow client={props.client} k={KEYS.crewTint} dflt title="shell-settings.crew-tint" hint="shell-settings.crew-tint.hint" />
      </SettingsGroup>
      <SettingsGroup part="settings.general.voice">
        <Voice client={props.client} />
      </SettingsGroup>
      {/* what other plugins put at the end of General (wisp.update's Updates row, as v1 had it here) */}
      <Slot input="shell.settings:general" layout="contents" />
    </>
  );
}
