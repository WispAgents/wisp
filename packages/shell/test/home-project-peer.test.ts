// New task's projects list holds every connected computer's projects (a cloud box's `app` at /home/wisp/…). It took
// the first one by id or by place in the list, so on this computer it could start in the box's folder: runtime.create
// refused it ("Not a project folder … it isn't on this computer") and Send looked stuck.
import { expect, test } from 'vitest';
import { isOn, launchProject, placeValue, readPlace } from '../src/frame/project-pick.ts';
import type { ProjectView } from '../src/frame/rows-view.ts';
import home from '../src/frame/HomeView.tsx?raw';

const box: ProjectView = { id: 'app', name: 'app', path: '/home/wisp/.wisp/repos/app/hub', color: '', peer: 'bfb49c' };
const boxWisp: ProjectView = { id: 'wisp', name: 'wisp', path: '/home/wisp/.wisp/repos/wisp', color: '', peer: 'bfb49c' };
const mine: ProjectView = { id: 'wisp', name: 'wisp', path: '/Users/me/wisp', color: '', peer: 'local' };
const bare: ProjectView = { id: 'notes', name: 'notes', path: '/Users/me/notes', color: '' };

test('launch_project_defaults_to_one_on_this_computer', () => {
  expect(launchProject([box, mine], undefined, 'local')).toBe(mine);
  expect(launchProject([box, mine], 'gone', 'local')).toBe(mine);
  // only other computers' projects: the first, set up here through Run on's checkout
  expect(launchProject([box], undefined, 'local')).toBe(box);
  expect(launchProject([], undefined, 'local')).toBeUndefined();
});

test('launch_project_prefers_this_computers_project_of_a_shared_name', () => {
  expect(launchProject([boxWisp, mine], 'wisp', 'local')).toBe(mine);
  // picked on purpose: another computer's project stays picked
  expect(launchProject([box, mine], 'app', 'local')).toBe(box);
});

test('a_project_row_without_its_computer_is_this_ones', () => {
  expect(isOn(bare, 'local')).toBe(true);
  expect(isOn(box, 'local')).toBe(false);
  expect(isOn(undefined, 'local')).toBe(true);
});

test('another_computers_project_is_placed_from_its_own_computer', () => {
  // its folder's origin is read where the folder is, and a computer that isn't connected is said, not waited on
  expect(home).toMatch(/const from = \(p\?\.peer \?\? home\) as PeerId;/);
  expect(home).toMatch(/placeOn\(\{ cwd: p\.path, peer, home: from,/);
  expect(home).toMatch(/peers\.status\(from\)\(\)\.kind !== 'online'/);
});

// going back to New task picked another project: its pick was a plain signal, reset on each visit to the list's first
test('new_tasks_place_pick_is_kept_and_read_back', () => {
  expect(readPlace(placeValue(['b', 'c']))).toEqual({ where: 'b', also: ['c'] });
  expect(readPlace(placeValue([]))).toEqual({ where: 'none', also: undefined });
  expect(readPlace('')).toEqual({ where: undefined, also: undefined });
  expect(readPlace(undefined)).toEqual({ where: undefined, also: undefined });
  // the selector's pick is a device setting, not a signal Home's next mount starts over
  expect(home).toMatch(/settings\.get\('shell\.home\.place'\)/);
  expect(home).not.toMatch(/const \[where, setWhere\] = createSignal/);
});
