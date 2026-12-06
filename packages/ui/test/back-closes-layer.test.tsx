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
