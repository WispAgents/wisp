// R2-01: Android Back with a menu, sheet or dialog open closed it AND went back a page (from the Tasks ⋮ menu it left
// the app). closeTopLayer is what the phone's Back asks first: it closes only the overlay on top, says it took Back,
// and the page's own Escape listener (Back, leave selection) finds it handled.
import { afterEach, beforeAll, expect, test, vi } from 'vitest';
import { frame, mount, part, tick, until } from './helpers.tsx';
import { Menu, type MenuEntry } from '../src/controls/Menu.tsx';
import { Dialog, Sheet } from '../src/controls/Dialog.tsx';
import { Button } from '../src/controls/Button.tsx';
import { Input } from '../src/controls/Input.tsx';
import { preloadControls } from '../src/controls/lazy-part.ts';
import { closeMenus, closeTopLayer, topLayer } from '../src/core/layers.ts';

beforeAll(() => preloadControls());

const items: MenuEntry[] = [
  { value: 'select', label: 'Select' },
  { value: 'archive', label: 'Archive' },
];
const pageEscape = vi.fn();
const onPage = (e: KeyboardEvent): void => void (e.key === 'Escape' && !e.defaultPrevented && pageEscape()); // as the shell's keys and PhoneHead's do
afterEach(() => {
  document.removeEventListener('keydown', onPage);
  pageEscape.mockReset();
});

async function openMenu(): Promise<void> {
  mount(() => <Menu items={items} onSelect={() => {}} trigger={{ icon: 'dots', 'aria-label': 'More' }} part="tasks.more" />);
  part('tasks.more.trigger')?.click();
  await until(() => part('tasks.more')?.getAttribute('data-state') === 'open', 2000);
}

test('back_with_nothing_open_is_not_taken', () => {
  mount(() => <Button>Plain page</Button>);
  expect(topLayer()).toBeUndefined();
  expect(closeTopLayer()).toBe(false);
});

test('back_with_a_menu_open_closes_only_the_menu', async () => {
  await openMenu();
  document.addEventListener('keydown', onPage);
  expect(topLayer()).toBe(part('tasks.more'));
  expect(closeTopLayer()).toBe(true);
  await until(() => part('tasks.more')?.getAttribute('data-state') !== 'open', 2000);
  expect(pageEscape).not.toHaveBeenCalled();
  // closed: the next Back is the page's
  expect(topLayer()).toBeUndefined();
  expect(closeTopLayer()).toBe(false);
});

test('back_with_a_sheet_open_closes_the_sheet', async () => {
  mount(() => (
    <Sheet title="Add computer" open part="computers.add">
      <Button>Add</Button>
    </Sheet>
  ));
  await tick(30);
  await frame();
  expect(part('computers.add')).not.toBeNull();
  document.addEventListener('keydown', onPage);
  expect(closeTopLayer()).toBe(true);
  await until(() => part('computers.add') === null, 2000);
  expect(pageEscape).not.toHaveBeenCalled();
});

test('back_closes_the_dialog_on_top_of_a_sheet_and_leaves_the_sheet', async () => {
  mount(() => (
    <Sheet title="Task" open part="task.sheet">
      <Dialog title="Stop Claude Code?" open part="task.stop" footer={<Button>Stop</Button>}>
        It stops now.
      </Dialog>
    </Sheet>
  ));
  await tick(30);
  await frame();
  await until(() => part('task.stop') !== null, 2000);
  expect(topLayer()).toBe(part('task.stop'));
  expect(closeTopLayer()).toBe(true);
  await until(() => part('task.stop') === null, 2000);
  expect(part('task.sheet')).not.toBeNull();
});

test('going_to_the_background_closes_a_menu_but_keeps_a_sheet', async () => {
  await openMenu();
  closeMenus();
  await until(() => part('tasks.more')?.getAttribute('data-state') !== 'open', 2000);
  mount(() => (
    <Sheet title="Add computer" open part="computers.keep">
      <Button>Add</Button>
    </Sheet>
  ));
  await tick(30);
  await frame();
  closeMenus();
  await tick(30);
  expect(part('computers.keep')).not.toBeNull();
});

// what has the focus inside the overlay hears Back first, as it hears Escape: an inline edit's field takes it back (a
// sheet's submenu steps out the same way), and the overlay stays
test('back_in_a_field_that_answers_escape_goes_to_the_field_and_the_dialog_stays', async () => {
  const onEscape = vi.fn();
  mount(() => (
    <Dialog title="Rename" open part="task.rename">
      <Input aria-label="Title" part="rename.field" value="Old" onEscape={onEscape} />
    </Dialog>
  ));
  await tick(30);
  await frame();
  const field = part('rename.field')?.querySelector('input') ?? part('rename.field');
  field?.focus();
  document.addEventListener('keydown', onPage);
  expect(closeTopLayer()).toBe(true);
  await tick(10);
  expect(onEscape).toHaveBeenCalledTimes(1);
  expect(part('task.rename')).not.toBeNull();
  expect(pageEscape).not.toHaveBeenCalled();
});

// R3-01: Back from a phone's Settings sub-page (Settings → Notifications) closed Settings (its sheet took the Escape
// Back sends), landing on Tasks, and the next Back left the app. A pane's Back is the list; the list's closes Settings.
test('back_on_a_phone_settings_pane_goes_up_to_the_list_and_back_on_the_list_closes_settings', async () => {
  const { settingsPhone } = await import('../src/settings/settings-phone-load.ts');
  const { PlatformLookProvider } = await import('../src/platform/PlatformLook.tsx');
  const { SettingsFrame } = await import('../src/settings/SettingsFrame.tsx');
  const { createSignal } = await import('solid-js');
  await settingsPhone.load();
  const [view, setView] = createSignal<'list' | 'pane'>('pane');
  let open = true;
  const ups: string[] = [];
  mount(() => (
    <PlatformLookProvider look={() => 'android'}>
      <Sheet title="Settings" open size="full" part="phone.settings" onOpenChange={(o) => (open = o)}>
        <SettingsFrame
          title="Settings"
          groups={[{ id: 'general', items: [{ id: 'notifications', label: 'Notifications', icon: 'bell' }] }]}
          current="notifications"
          onPick={() => setView('pane')}
          paneTitle="Notifications"
          view={view()}
          onUp={() => {
            ups.push('up');
            setView('list');
          }}
          upLabel="Back"
          onClose={() => (open = false)}
          onKeyDown={(e) => void (e.key === 'Escape' && !e.defaultPrevented && (open = false))}
          closeLabel="Close"
        >
          <p>the pane</p>
        </SettingsFrame>
      </Sheet>
    </PlatformLookProvider>
  ));
  await tick(30);
  await frame();
  await until(() => document.querySelector('[data-kit="phone-page"][data-view="pane"]') !== null, 2000);
  (document.activeElement as HTMLElement | null)?.blur();
  expect(closeTopLayer(), 'Back is taken').toBe(true);
  await tick(30);
  expect(ups, 'up to the list').toEqual(['up']);
  expect(open, 'Settings stays open').toBe(true);
  expect(document.querySelector('[data-kit="phone-page"]')?.getAttribute('data-view')).toBe('list');
  // on the list, Back closes Settings
  expect(closeTopLayer()).toBe(true);
  await until(() => !open, 2000);
  expect(ups).toEqual(['up']);
});
