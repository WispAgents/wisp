// The phone apps' agent picker and agent settings (owner 2026-12-04, docs/ux/2026-12-04-phone-agents.md option A and
// S1–S3): one sheet that steps in (the harnesses as a list, each choice a row that opens its page in the same sheet,
// Back in its head), a choice setting as a row saying its value that opens a sheet of radios, and Settings' master list
// pushed on a phone with a foot under it. The browser keeps the two panes, the select and the chips.
import { afterEach, expect, test } from 'vitest';
import { createContext, createSignal, useContext, type JSX } from 'solid-js';
import { mount, until } from './helpers.tsx';
import { HarnessPicker, PlatformLookProvider, SelectSetting, SettingsMasterDetail, type HarnessPickerPane, type HarnessPickerRow, type Look } from '../src/index.ts';
import { cap, paneValue, rowTap, valueOf } from '../src/app/HarnessSheet.tsx';

afterEach(() => {
  document.body.innerHTML = '';
});

test('the_sheet_s_pure_parts_say_a_value_and_what_a_tap_does', () => {
  expect(valueOf([{ id: 'a', label: 'Auto' }, { id: 'w', label: 'Work' }], 'w')).toBe('Work');
  expect(valueOf([{ id: 'a', label: 'Auto' }], 'gone')).toBe('');
  const pane: HarnessPickerPane = { label: 'Model', groups: [{ items: [{ id: '', label: 'Default' }] }, { head: 'More', items: [{ id: 'o', label: 'Opus 5.5' }] }], value: 'o', onPick: () => undefined, empty: '' };
  expect(paneValue(pane)).toBe('Opus 5.5');
  expect(rowTap({ id: 'c', name: 'Claude Code', sub: '' })).toBe('use');
  expect(rowTap({ id: 'o', name: 'opencode', sub: 'Not set up', off: true })).toBe('open');
  expect(rowTap({ id: 'q', name: 'Recent & favourites', sub: '', opens: true })).toBe('open');
  expect(cap('quick and light')).toBe('Quick and light');
  expect(cap(undefined)).toBeUndefined();
});

function picker(look: Look, log: string[]): { readonly inUse: () => string } {
  const [inUse, setInUse] = createSignal('claude');
  const [focused, setFocused] = createSignal('claude');
  const [effort, setEffort] = createSignal('');
  const [account, setAccount] = createSignal('');
  const rows: HarnessPickerRow[] = [
    { id: 'claude', name: 'Claude Code', sub: 'Ready · 2 accounts' },
    { id: 'codex', name: 'Codex', sub: 'Ready' },
    { id: 'opencode', name: 'opencode', sub: 'Not set up', off: true },
  ];
  const pane = (): HarnessPickerPane =>
    focused() === 'opencode'
      ? { label: 'Model', groups: [], value: '', onPick: () => undefined, empty: '', body: <p data-test="setup">Install opencode</p> }
      : {
          label: 'Model',
          groups: [{ items: [{ id: '', label: 'Default', hint: `Whatever ${focused()} is set to` }, { id: 'opus', label: 'Opus 5.5' }] }],
          value: '',
          onPick: (id) => log.push(`model:${id}`),
          empty: 'No models',
          thinking: { stops: ['', 'low', 'high'], value: effort(), onChange: (v) => (log.push(`think:${v}`), setEffort(v)), heading: 'Thinking', label: (v) => (v === '' ? 'Default' : v === 'low' ? 'Low' : 'High'), hint: (v) => (v === 'low' ? 'quick and light' : ''), aria: { label: 'Thinking', valueText: (v) => v } },
          accounts: { label: 'Account', options: [{ id: '', label: 'Auto' }, { id: 'work', label: 'Work', off: true, title: 'At its limit' }], value: account(), onPick: (id) => (log.push(`acct:${id}`), setAccount(id)) },
        };
  mount(() => (
    <PlatformLookProvider look={() => look}>
      <HarnessPicker
        anchor={() => null}
        label="Harness and model"
        head="Harness"
        rows={rows}
        inUse={inUse()}
        inUseLabel="In use"
        focused={focused()}
        onPreview={(id) => (log.push(`preview:${id}`), setFocused(id))}
        onUse={(id) => (log.push(`use:${id}`), setInUse(id), setFocused(id))}
        pane={pane()}
        onClose={() => log.push('close')}
        setup={{ label: 'Set up another agent', onClick: () => log.push('setup') }}
        phone={{ title: 'Agent', section: 'For this task', back: 'Back' }}
      />
    </PlatformLookProvider>
  ));
  return { inUse };
}

const title = (): string => document.querySelector('[data-part="runner.picker.sheet"] [data-kit="dialog-title"]')?.textContent ?? '';
const rowNamed = (name: string): HTMLButtonElement | undefined => [...document.querySelectorAll<HTMLButtonElement>('[data-kit="hs-row"]')].find((b) => b.textContent?.startsWith(name));
const back = (): HTMLButtonElement | null => document.querySelector<HTMLButtonElement>('[data-part="runner.picker.sheet"] [data-back]');

for (const look of ['android', 'ios'] as const) {
  test(`on_${look}_the_picker_is_one_sheet_listing_every_harness_and_the_in_use_one_s_choices_with_their_values`, async () => {
    const log: string[] = [];
    picker(look, log);
    await until(() => title() === 'Agent');
    expect(document.querySelector('[data-kit="picker"]'), 'no two panes').toBeNull();
    const harnesses = [...document.querySelectorAll('[data-part~="runner.sheet.harnesses"] [data-kit="hs-row"]')].map((b) => b.querySelector('b')?.textContent);
    expect(harnesses).toEqual(['Claude Code', 'Codex', 'opencode', 'Set up another agent']);
    expect(rowNamed('Claude Code')?.getAttribute('aria-checked')).toBe('true');
    expect(rowNamed('opencode')?.getAttribute('role'), "one that can't run opens its page, it isn't a radio").toBeNull();
    expect(document.querySelector('[data-kit="hs-head"]')?.textContent).toBe('For this task');
    const choices = [...document.querySelectorAll('[data-part~="runner.sheet.choices"] [data-kit="hs-row"]')].map((b) => `${b.querySelector('b')?.textContent}=${b.querySelector('[data-kit="hs-value"]')?.textContent}`);
    expect(choices).toEqual(['Model=Default', 'Thinking=Default', 'Account=Auto']);
    expect(back(), 'no Back on the first page').toBeNull();
  });
}

for (const look of ['android', 'ios'] as const) {
  // owner 2026-12-06 (IOS-20): a pick returns, as iOS and M3 pickers do; it stayed open before
  test(`on_${look}_a_harness_tap_uses_it_and_closes_the_sheet`, async () => {
    const log: string[] = [];
    const p = picker(look, log);
    await until(() => title() === 'Agent');
    rowNamed('Codex')?.click();
    expect(log).toEqual(['use:codex', 'close']);
    expect(p.inUse()).toBe('codex');
  });
}

test('a_harness_that_can_t_run_opens_its_page_and_does_not_close', async () => {
  const log: string[] = [];
  picker('ios', log);
  await until(() => title() === 'Agent');
  rowNamed('opencode')?.click();
  await until(() => title() === 'opencode');
  expect(log).not.toContain('close');
});

test('a_choice_row_opens_its_page_in_the_same_sheet_a_pick_commits_and_comes_back_and_back_comes_back', async () => {
  const log: string[] = [];
  picker('ios', log);
  await until(() => title() === 'Agent');
  document.querySelector<HTMLButtonElement>('[data-part~="runner.sheet.think"]')?.click();
  await until(() => title() === 'Thinking');
  expect(document.querySelectorAll('[data-part="runner.picker.sheet"]').length, 'still one sheet').toBe(1);
  const levels = [...document.querySelectorAll('[data-part~="runner.sheet.think"] [role="radio"]')].map((b) => b.textContent);
  expect(levels).toEqual(['Default', 'LowQuick and light', 'High']);
  [...document.querySelectorAll<HTMLButtonElement>('[role="radio"]')].find((b) => b.textContent === 'High')?.click();
  await until(() => title() === 'Agent');
  expect(log).toEqual(['think:high']);
  expect(document.querySelector('[data-part~="runner.sheet.think"] [data-kit="hs-value"]')?.textContent).toBe('High');
  // an account it can't take is greyed and does nothing
  document.querySelector<HTMLButtonElement>('[data-part~="runner.sheet.account"]')?.click();
  await until(() => title() === 'Account');
  [...document.querySelectorAll<HTMLButtonElement>('[role="radio"]')].find((b) => b.textContent?.startsWith('Work'))?.click();
  expect(title(), 'stays on the page').toBe('Account');
  back()?.click();
  await until(() => title() === 'Agent');
  // the model page: its options, the caller's pick
  document.querySelector<HTMLButtonElement>('[data-part~="runner.sheet.model"]')?.click();
  await until(() => title() === 'Model');
  [...document.querySelectorAll<HTMLButtonElement>('[data-kit="hs-opt"] [role="radio"]')].find((b) => b.textContent === 'Opus 5.5')?.click();
  expect(log).toEqual(['think:high', 'model:opus']);
});

test('a_harness_that_can_t_run_opens_its_set_up_page_and_back_shows_the_one_in_use_again', async () => {
  const log: string[] = [];
  picker('android', log);
  await until(() => title() === 'Agent');
  rowNamed('opencode')?.click();
  await until(() => title() === 'opencode');
  expect(document.querySelector('[data-test="setup"]')?.textContent).toBe('Install opencode');
  // its sign-in or set-up sits in the page's inset, never flush to the sheet's edge (the user's screenshot, 2026-12-04)
  expect(document.querySelector('[data-test="setup"]')?.parentElement?.getAttribute('data-kit')).toBe('hs-body');
  back()?.click();
  await until(() => title() === 'Agent');
  expect(log).toEqual(['preview:opencode', 'preview:claude']);
  expect(document.querySelector('[data-part~="runner.sheet.model"]'), "the in-use harness's choices again").not.toBeNull();
  rowNamed('Set up another agent')?.click();
  expect(log.at(-1)).toBe('setup');
});

test('in_the_browser_the_picker_keeps_its_two_panes', async () => {
  picker('web', []);
  await until(() => document.querySelector('[data-kit="picker"]') !== null);
  expect(document.querySelector('[data-kit="hs"]')).toBeNull();
});

function select(look: Look, set: string[]): void {
  const [v, setV] = createSignal('on');
  mount(() => (
    <PlatformLookProvider look={() => look}>
      <SelectSetting
        title="Lean Claude Code runs"
        description="Without telemetry, error reports and update checks."
        source={{ value: v, set: (x: string) => (set.push(x), setV(x)) }}
        items={[
          { value: 'off', label: 'Off' },
          { value: 'on', label: "wisp's side runs" },
          { value: 'all', label: 'All Claude runs', disabled: true },
        ]}
      />
    </PlatformLookProvider>
  ));
}

test('on_a_phone_a_choice_setting_is_a_row_saying_its_value_that_opens_its_choices_and_why', async () => {
  const set: string[] = [];
  select('android', set);
  const row = document.querySelector<HTMLButtonElement>('[data-kit="pick-row"]');
  expect(row?.closest('[data-kit="settings-row"]')?.hasAttribute('data-pick')).toBe(true);
  expect(row?.textContent).toBe("wisp's side runs");
  expect(document.querySelector('select, [data-kit="select"]'), 'no field').toBeNull();
  row?.click();
  await until(() => document.querySelector('[data-kit="pick-list"]') !== null);
  expect(document.querySelector('[data-kit="pick-why"]')?.textContent).toBe('Without telemetry, error reports and update checks.');
  const opts = [...document.querySelectorAll<HTMLButtonElement>('[data-kit="pick-opt"]')];
  expect(opts.map((o) => `${o.textContent}:${o.getAttribute('aria-checked')}`)).toEqual(['Off:false', "wisp's side runs:true", 'All Claude runs:false']);
  opts[2]?.click();
  expect(set, 'a disabled choice does nothing').toEqual([]);
  opts[0]?.click();
  expect(set).toEqual(['off']);
  await until(() => document.querySelector('[data-kit="pick-list"]') === null);
  expect(row?.textContent).toBe('Off');
});

test('in_the_browser_a_choice_setting_keeps_its_select', () => {
  select('web', []);
  expect(document.querySelector('[data-kit="pick-row"]')).toBeNull();
});

for (const look of ['android', 'web'] as const) {
  test(`${look === 'web' ? 'in_the_browser_the_master_list_ignores_its_phone_part' : 'on_a_phone_the_master_list_is_a_page_with_its_foot_and_an_item_opens_by_the_caller_s_navigation'}`, () => {
    const [opened, setOpened] = createSignal(false);
    const log: string[] = [];
    mount(() => (
      <PlatformLookProvider look={() => look}>
        <SettingsMasterDetail
          label="Agents"
          items={[
            { id: 'general', label: 'General' },
            { id: 'claude', label: 'Claude Code' },
          ]}
          selected="general"
          onSelect={(id) => log.push(`select:${id}`)}
          empty="None"
          phone={{ opened: opened(), onOpen: (id) => (log.push(`open:${id}`), setOpened(true)), footLabel: 'Every agent', foot: () => <p data-test="foot">Browser</p>, hide: ['general'] }}
        >
          <p data-test="detail">Claude Code's settings</p>
        </SettingsMasterDetail>
      </PlatformLookProvider>
    ));
    const root = document.querySelector('[data-kit="settings-master"]');
    const items = (): string[] => [...document.querySelectorAll('[data-kit="settings-master-item"]')].map((b) => b.textContent ?? '');
    if (look === 'web') {
      expect(root?.hasAttribute('data-stack')).toBe(false);
      expect(items()).toEqual(['General', 'Claude Code']);
      expect(document.querySelector('[data-test="foot"]')).toBeNull();
      document.querySelector<HTMLButtonElement>('[data-id="claude"]')?.click();
      expect(log).toEqual(['select:claude']);
      return;
    }
    expect(root?.hasAttribute('data-stack')).toBe(true);
    expect(root?.hasAttribute('data-open')).toBe(false);
    expect(items(), 'what the foot holds is left out').toEqual(['Claude Code']);
    expect(document.querySelector('[data-kit="settings-master-foot"] [data-kit="settings-master-group"]')?.textContent).toBe('Every agent');
    expect(document.querySelector('[data-test="foot"]')).not.toBeNull();
    document.querySelector<HTMLButtonElement>('[data-id="claude"]')?.click();
    expect(log).toEqual(['open:claude']);
    expect(root?.hasAttribute('data-open')).toBe(true);
    expect(document.querySelector('[data-kit="settings-master-back"]'), "the screen's Back goes up").toBeNull();
  });
}

// a foot that reads its context (Settings → Agents' General reads the shell's): a tap reads `phone` in its handler, and
// the foot made there (outside any owner) threw "useShell() outside the shell", so the tap opened nothing
const Ctx = createContext<string>();
function NeedsCtx(): JSX.Element {
  const v = useContext(Ctx);
  if (v === undefined) throw new Error('outside the provider');
  return <p data-test="ctx">{v}</p>;
}

test('a_tap_on_a_phone_list_item_opens_it_while_the_foot_reads_its_context', () => {
  const opened: string[] = [];
  const errors: unknown[] = [];
  const onError = (e: ErrorEvent): void => void errors.push(e.error);
  addEventListener('error', onError);
  mount(() => (
    <Ctx.Provider value="shell">
      <PlatformLookProvider look={() => 'ios'}>
        <SettingsMasterDetail label="Agents" items={[{ id: 'codex', label: 'Codex' }]} selected="" onSelect={() => undefined} empty="None" phone={{ opened: false, onOpen: (id) => opened.push(id), foot: () => <NeedsCtx /> }}>
          <p>detail</p>
        </SettingsMasterDetail>
      </PlatformLookProvider>
    </Ctx.Provider>
  ));
  expect(document.querySelector('[data-test="ctx"]')?.textContent).toBe('shell');
  document.querySelector<HTMLButtonElement>('[data-id="codex"]')?.click();
  removeEventListener('error', onError);
  expect(errors).toEqual([]);
  expect(opened).toEqual(['codex']);
});
