// A floating layer opened from inside a Dialog is drawn inside it (controls/layer-host.ts): a menu, a Select's list, a
// Combobox's list, a Popover. Drawn on the page, its rows took the focus out of the dialog's focus trap, the trap took
// it straight back, and the layer closed as the pointer reached it: a project's right-click in Switch project (⌘P)
// vanished before Edit project… could be clicked.
import { beforeAll, expect, test, vi } from 'vitest';
import { mount, part, tick } from './helpers.tsx';
import { ContextMenu } from '../src/controls/Menu.tsx';
import { Dialog } from '../src/controls/Dialog.tsx';
import { Select } from '../src/controls/Select.tsx';
import { Combobox } from '../src/controls/Combobox.tsx';
import { Popover } from '../src/controls/Popover.tsx';
import { preloadControls } from '../src/controls/lazy-part.ts';

beforeAll(async () => {
  await preloadControls();
});

test('ContextMenu in a dialog: drawn inside it, and a row taking the focus keeps it open', async () => {
  const onSelect = vi.fn();
  mount(() => (
    <Dialog open title="Switch project" part="t.dlg">
      <ContextMenu items={[{ value: 'edit', label: 'Edit project…' }, { value: 'remove', label: 'Remove project' }]} onSelect={onSelect} part="t.dlg.menu">
        <span>grid</span>
      </ContextMenu>
    </Dialog>
  ));
  await tick(30);
  part('t.dlg.menu.area')?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 60 }));
  await tick(30);
  const menu = part('t.dlg.menu');
  expect(menu?.getAttribute('data-state')).toBe('open');
  expect(menu?.closest('[role="dialog"][aria-modal="true"]')).not.toBeNull();
  // the pointer reaching a row focuses it: the dialog's trap leaves it there, so the menu stays
  const item = document.querySelector<HTMLElement>('[data-part="t.dlg.menu.item"]');
  item?.focus();
  await tick(30);
  expect(menu?.getAttribute('data-state')).toBe('open');
  item?.click();
  await tick(30);
  expect(onSelect).toHaveBeenCalledWith('edit');
});

const TRAP = '[data-kit="dialog"][aria-modal="true"]';
const ITEMS = [
  { value: 'a', label: 'Alpha' },
  { value: 'b', label: 'Beta' },
];

test('Select in a dialog: its list is drawn inside it and stays open as an option takes the focus', async () => {
  const onChange = vi.fn();
  mount(() => (
    <Dialog open title="Settings" part="t.sdlg">
      <Select items={ITEMS} value="a" onChange={onChange} aria-label="Model" />
    </Dialog>
  ));
  await tick(30);
  document.querySelector<HTMLElement>('[data-kit="select-trigger"]')?.click();
  await tick(30);
  const list = document.querySelector<HTMLElement>('[data-kit="listbox"]');
  expect(list?.getAttribute('data-state')).toBe('open');
  expect(list?.closest(TRAP)).not.toBeNull();
  list?.querySelector<HTMLElement>('[data-kit="option"]:last-child')?.focus();
  await tick(30);
  expect(list?.getAttribute('data-state')).toBe('open');
});

test('Combobox in a dialog: its list is drawn inside it', async () => {
  mount(() => (
    <Dialog open title="Settings" part="t.cdlg">
      <Combobox items={ITEMS} value="a" onChange={vi.fn()} aria-label="Model" emptyText="None" />
    </Dialog>
  ));
  await tick(30);
  document.querySelector<HTMLElement>('[data-kit="combobox-trigger"]')?.click();
  await tick(30);
  const list = document.querySelector<HTMLElement>('[data-kit="listbox"]');
  expect(list?.getAttribute('data-state')).toBe('open');
  expect(list?.closest(TRAP)).not.toBeNull();
});

test('Popover in a dialog: its card is drawn inside it and keeps the focus it takes', async () => {
  mount(() => (
    <Dialog open title="Settings" part="t.pdlg">
      <Popover trigger={{ icon: 'info', 'aria-label': 'About' }} title="About" part="t.pdlg.pop">
        <button type="button" data-part="t.pdlg.inner">ok</button>
      </Popover>
    </Dialog>
  ));
  await tick(30);
  part('t.pdlg.pop.trigger')?.click();
  await tick(30);
  const card = part('t.pdlg.pop');
  expect(card?.getAttribute('data-state')).toBe('open');
  expect(card?.closest(TRAP)).not.toBeNull();
  part('t.pdlg.inner')?.focus();
  await tick(30);
  expect(document.activeElement).toBe(part('t.pdlg.inner'));
  expect(card?.getAttribute('data-state')).toBe('open');
});

test('ContextMenu on the page: still drawn on the page', async () => {
  mount(() => (
    <ContextMenu items={[{ value: 'rename', label: 'Rename' }]} onSelect={vi.fn()} part="t.page.menu">
      <span>a task</span>
    </ContextMenu>
  ));
  await tick(10);
  part('t.page.menu.area')?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 60 }));
  await tick(10);
  const menu = part('t.page.menu');
  expect(menu?.getAttribute('data-state')).toBe('open');
  expect(menu?.closest('[role="dialog"]')).toBeNull();
});
