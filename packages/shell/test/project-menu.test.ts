// A project's right-click menu (v1 #663): Edit project… and Remove project, what saving sends and how the list's pick
// follows a project renamed or removed.
import { expect, test, vi } from 'vitest';
import type { ShellContext } from '../src/contract.ts';
import { PROJECT_EDIT, PROJECT_REMOVE, editPlan, pickAfter, projectMenu } from '../src/frame/project-menu.ts';

const api = { id: 'api', name: 'api', color: 'teal' };

test('editing_a_project_sends_only_what_changed_and_a_blank_name_sends_nothing', () => {
  expect(editPlan(api, 'api', 'teal', ['api', 'web'])).toEqual({});
  expect(editPlan(api, '  api ', 'rose', ['api', 'web'])).toEqual({ color: 'rose' });
  // a new name is a resource name, as the Projects sheet's rename makes it; a taken one gets -2
  expect(editPlan(api, 'Back end', 'teal', ['api', 'web'])).toEqual({ to: 'Back-end' });
  expect(editPlan(api, 'web', 'amber', ['api', 'web'])).toEqual({ to: 'web-2', color: 'amber' });
  expect(editPlan(api, '   ', 'rose', ['api'])).toEqual({});
});

test('the_lists_pick_follows_a_project_renamed_or_removed', () => {
  expect(pickAfter('api', 'api', 'backend')).toBe('backend');
  expect(pickAfter('web,api', 'api', 'backend')).toBe('web,backend');
  // removed: the pick lets go of it, All when it was the only one
  expect(pickAfter('api', 'api')).toBe('all');
  expect(pickAfter('api,web', 'api')).toBe('web');
  // not in the pick: left as it is
  expect(pickAfter('all', 'api')).toBe('all');
  expect(pickAfter('web', 'api', 'backend')).toBe('web');
});

test('the_menu_offers_edit_and_remove_and_each_opens_its_dialog_for_that_project', () => {
  const navigate = vi.fn();
  const ctx = { t: (k: string) => k, navigate, client: { home: () => 'me' } } as unknown as ShellContext;
  const m = projectMenu(ctx, { id: 'api' });
  expect(m.items.map((i) => ('value' in i ? i.value : undefined))).toEqual(['edit', 'remove']);
  expect(m.items[1]).toMatchObject({ danger: true });
  m.select('edit');
  expect(navigate).toHaveBeenLastCalledWith({ t: 'openOverlay', overlay: { kind: 'dialog', id: PROJECT_EDIT, params: { id: 'api', peer: 'me' } } });
  projectMenu(ctx, { id: 'web', peer: 'box' }).select('remove');
  expect(navigate).toHaveBeenLastCalledWith({ t: 'openOverlay', overlay: { kind: 'dialog', id: PROJECT_REMOVE, params: { id: 'web', peer: 'box' } } });
  m.select('nope');
  expect(navigate).toHaveBeenCalledTimes(2);
});
