// The owner (2026-12-11): each project its own colour, which you can change.
import { expect, test } from 'vitest';
import { AUTO_PROJECT_COLORS, projectColor, projectList, taskProject, taskProjects } from '../src/frame/rows-view.ts';

test('a_project_keeps_the_colour_it_has_and_one_without_gets_one_from_its_name', () => {
  expect(projectColor('api', 'rose')).toBe('rose');
  expect(projectColor('api', 'slate')).toBe('slate');
  // none stored (or one wisp doesn't know): a colour, never grey, the same every time
  const c = projectColor('api', undefined);
  expect(AUTO_PROJECT_COLORS).toContain(c);
  expect(projectColor('api', '')).toBe(c);
  expect(projectColor('api', 'chartreuse')).toBe(c);
  // different names spread over the colours
  expect(new Set(['api', 'web', 'ios-app', 'billing', 'router', 'docs', 'infra', 'wisp'].map((n) => projectColor(n, undefined))).size).toBeGreaterThan(3);
});

test('the_project_list_and_a_tasks_marks_use_that_colour', () => {
  const ps = projectList([{ id: 'api', body: { path: '/w/api' } }, { id: 'web', body: { path: '/w/web', color: 'teal' } }], []);
  expect(ps.find((p) => p.id === 'web')?.color).toBe('teal');
  expect(ps.find((p) => p.id === 'api')?.color).toBe(projectColor('api', undefined));
  expect(taskProject({ summary: { cwd: '/w/web/src' } }, ps)).toEqual({ name: 'web', color: 'teal' });
  // a folder in no project: its name, coloured by it; nothing at all: grey and no name
  expect(taskProject({ summary: { cwd: '/x/tools', project: 'tools' } }, ps)).toEqual({ name: 'tools', color: projectColor('tools', undefined) });
  expect(taskProject({ summary: {} }, ps)).toEqual({ name: '', color: 'slate' });
});

// The owner (2026-12-11): "also check when a task ran on multiple projects".
test('a_task_in_several_projects_lists_each_once_its_own_first', () => {
  const ps = projectList([{ id: 'api', body: { path: '/w/api', color: 'rose' } }, { id: 'web', body: { path: '/w/web', color: 'teal' } }], []);
  // runtime.create's extra folders (`body.dirs`): each as the project that holds it, a folder in none by its name
  expect(taskProjects({ summary: { cwd: '/w/web' }, body: { dirs: ['/w/api/', '/w/web/docs', '/x/tools'] } }, ps)).toEqual([
    { id: 'web', name: 'web', color: 'teal' },
    { id: 'api', name: 'api', color: 'rose' },
    { name: 'tools', color: projectColor('tools', undefined) },
  ]);
  // ship's worktrees in other repos (`summary.also`) name theirs by name, not id
  expect(taskProjects({ summary: { cwd: '/w/web', also: [{ project: 'api', branch: 'b' }] } }, ps).map((p) => p.id)).toEqual(['web', 'api']);
  // one project: just it
  expect(taskProjects({ summary: { cwd: '/w/web' } }, ps)).toEqual([{ id: 'web', name: 'web', color: 'teal' }]);
});
