// ADR-0165: each phone navigation's kind, from what was open and what is open (design/mobile-motion.md's table).
import { expect, test } from 'vitest';
import { initialNav, type ExtensionId, type Json, type Main, type Nav } from '@wisp/client';
import { navMotion } from '../src/frame/nav-motion.ts';
import { COMPUTERS_VIEW } from '../src/frame/destinations.ts';

const at = (main: Main, extra: Partial<Nav> = {}): Nav => ({ ...initialNav(390), main, ...extra });
const home: Main = { kind: 'home' };
const task = (id: string): Main => ({ kind: 'task', id: id as never });
const view = (id: string): Main => ({ kind: 'view', id: id as ExtensionId, params: null as Json });
const crew = (id: string): Main => ({ kind: 'crew', id: id as never });

test('a_task_opened_from_a_list_goes_forward_and_back_returns', () => {
  expect(navMotion(at(home), at(task('p:a')))).toBe('forward');
  expect(navMotion(at(task('p:a')), at(home))).toBe('back');
  // a member's page from Crew, and back
  expect(navMotion(at(view('crew.org')), at(crew('ada')))).toBe('forward');
  expect(navMotion(at(crew('ada')), at(view('crew.org')))).toBe('back');
  // a task from the Computers destination goes forward too, and Back leaves it for the list (the destination changes)
  expect(navMotion(at(view(COMPUTERS_VIEW)), at(task('p:a')))).toBe('forward');
});

test('the_next_and_previous_task_step_in_the_lists_order', () => {
  const order = ['p:a', 'p:b', 'p:c'];
  expect(navMotion(at(task('p:a')), at(task('p:b')), order)).toBe('step-next');
  expect(navMotion(at(task('p:c')), at(task('p:b')), order)).toBe('step-prev');
  // a task no longer in the list (or no order known) steps forward
  expect(navMotion(at(task('p:x')), at(task('p:b')), order)).toBe('step-next');
  expect(navMotion(at(task('p:c')), at(task('p:b')))).toBe('step-next');
});

test('a_destination_is_a_tab_and_the_same_one_doesnt_move', () => {
  expect(navMotion(at(home), at(view('crew.org')))).toBe('tab');
  expect(navMotion(at(view('crew.org')), at(view('stuff.page')))).toBe('tab');
  expect(navMotion(at(view('stuff.page')), at(view(COMPUTERS_VIEW)))).toBe('tab');
  expect(navMotion(at(home), at(home))).toBe('none');
  expect(navMotion(at(view('stuff.page')), at({ kind: 'view', id: 'stuff.page' as ExtensionId, params: { tab: 'apps' } }))).toBe('none');
});

test('overlays_the_side_sheet_and_the_split_layout_never_move_the_page', () => {
  const t = at(task('p:a'));
  expect(navMotion(t, { ...t, side: { kind: 'changes', id: 'p:a' as never } })).toBe('none');
  expect(navMotion(t, { ...t, overlays: [{ kind: 'sheet', id: 'x' as ExtensionId, params: null }] })).toBe('none');
  expect(navMotion(at(home, { layout: 'split' }), at(task('p:a'), { layout: 'split' }))).toBe('none');
  // a rotation that crosses the split width
  expect(navMotion(at(home), at(task('p:a'), { layout: 'split' }))).toBe('none');
});

test('one_pushed_page_for_another_kind_moves_forward', () => {
  expect(navMotion(at(task('p:a')), at(crew('ada')))).toBe('tab');
  expect(navMotion(at(crew('ada')), at(crew('turing')))).toBe('forward');
});
