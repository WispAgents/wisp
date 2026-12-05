// A subtask's head names the tasks above it (root › lead › title), each crumb opening its task; a page under a task
// (a workflow's board) still gets its one `parent` crumb, after the trail.
import { beforeAll, expect, test, vi } from 'vitest';
import { TaskHead } from '../src/index.ts';
import { mount } from './helpers.tsx';

// the crumbs come lazily (HeadCrumbs.tsx). Load their chunk first: in CI's one vitest run over every package, the
// first mount paid its cold transform inside `landed`'s 1 s wait and timed out (nightly 47497006708)
beforeAll(() => import('../src/app/HeadCrumbs.tsx'));

// wait for them to land
const landed = (host: Element) => vi.waitFor(() => expect(host.querySelector('[data-kit="sh-crumbs"]')).not.toBeNull());

const head = { title: 'Check key TTLs', color: 'blue', renameLabel: 'Rename', panelLabel: 'Panel', closeLabel: 'Close' } as const;

test('a_subtasks_head_shows_its_lineage_root_first_and_each_crumb_opens_its_task', async () => {
  const opened: string[] = [];
  const crumb = (id: string, label: string) => ({ id, label, onClick: () => opened.push(id) });
  const host = mount(() => <TaskHead {...head} trail={[crumb('p:root', 'Ship v2'), crumb('p:lead', 'Audit sync')]} trailLabel="Tasks above this one" />);
  await landed(host);
  const nav = host.querySelector('[data-kit="sh-crumbs"]');
  expect(nav?.getAttribute('aria-label')).toBe('Tasks above this one');
  expect(nav?.getAttribute('data-depth')).toBe('2');
  const crumbs = [...host.querySelectorAll<HTMLButtonElement>('[data-kit="sh-crumb"]')];
  expect(crumbs.map((c) => c.textContent)).toEqual(['Ship v2', 'Audit sync']);
  crumbs[1]?.click();
  crumbs[0]?.click();
  expect(opened).toEqual(['p:lead', 'p:root']);
  expect(host.querySelector('[data-kit="sh-title"]')?.textContent).toBe('Check key TTLs');
});

test('a_top_level_task_has_no_crumbs_and_a_board_keeps_its_parent_crumb_last', async () => {
  expect(mount(() => <TaskHead {...head} trail={[]} />).querySelector('[data-kit="sh-crumbs"]')).toBeNull();
  const host = mount(() => <TaskHead {...head} trail={[{ id: 'a', label: 'Lead', onClick: () => {} }]} parent={{ label: 'Task', onClick: () => {} }} />);
  await landed(host);
  expect([...host.querySelectorAll('[data-kit="sh-crumb"]')].map((c) => c.textContent)).toEqual(['Lead', 'Task']);
});
