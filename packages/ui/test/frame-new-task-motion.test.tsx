// ADR-0165: New task over the list. Opening, the frame leaves a copy of the list under it (Android grows the page out of
// the FAB over it); closing back to the list, the page leaves inside a copy of the frame. A task opening from New task
// (Send), or a page that isn't New task, leaves nothing: those are page transitions.
import { expect, test, vi } from 'vitest';
import { createSignal } from 'solid-js';
import { mount } from './helpers.tsx';
import { Frame } from '../src/index.ts';

const calls = vi.hoisted(() => [] as { kit: string | null; kind: string; within: string | null }[]);
vi.mock('../src/motion/leave.ts', async (real) => ({
  ...(await real<typeof import('../src/motion/leave.ts')>()),
  leave: (el: HTMLElement | undefined, kind: string, within?: HTMLElement) =>
    void calls.push({ kit: el?.getAttribute('data-pane') ?? el?.getAttribute('data-kit') ?? null, kind, within: within?.getAttribute('data-kit') ?? null }),
}));

test('new_task_leaves_the_list_under_it_opening_and_itself_inside_the_frame_closing', () => {
  const [page, setPage] = createSignal<'list' | 'main'>('list');
  const [behind, setBehind] = createSignal(false);
  mount(() => <Frame layout="stack" page={page()} behind={behind() && page() === 'main'} top={<span />} list={<span />} main={<span />} />);
  const open = (): void => {
    setBehind(true);
    setPage('main');
  };
  open();
  expect(calls).toEqual([{ kit: 'frame', kind: 'under', within: null }]);
  calls.length = 0;
  setPage('list'); // ×, Back
  setBehind(false);
  expect(calls).toEqual([{ kit: 'main', kind: 'new-task', within: 'frame' }]);
  calls.length = 0;
  // Send: New task becomes the task's page (no longer over the list): no copy
  open();
  calls.length = 0;
  setBehind(false);
  expect(calls).toEqual([]);
  // a task's page back to the list: the page transition's
  setPage('list');
  setPage('main');
  expect(calls).toEqual([]);
});
