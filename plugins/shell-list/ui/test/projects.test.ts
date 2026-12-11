// Projects reach the list (round 17): a task is in the project that holds its folder (v1 projectFor), so the
// project filter shows it; the row stays the same object while its project doesn't change (no repaint).
import { expect, test } from 'vitest';
import { projectList } from '@wisp/shell/pure';
import type { SessionRow } from '../src/types.ts';
import { flatSession } from '../src/model/wire.ts';
import { sections } from '../src/model/sections.ts';
import { inProjectOf, machinesByPeer, onMachine, withPeers } from '../src/state.ts';
import { runOf } from '../src/model/row.ts';

const row = (id: string, cwd: string): SessionRow =>
  flatSession({ id, title: id, state: 'review', agent: 'claude', created_at: 1, updated_at: 2, body: { cwd }, summary: { status: 'done', preview: '' } } as unknown as SessionRow);

test('a_task_is_in_the_project_holding_its_folder_and_the_filter_shows_only_that_projects_tasks', () => {
  const ps = projectList(
    [
      { id: 'web', body: { path: '/w/web' } },
      { id: 'api', body: { path: '/w/api' } },
    ],
    ['api'],
  );
  const raw = [row('a', '/w/web/src'), row('b', '/w/api'), row('c', '/tmp/x')];
  const rows = raw.map((r) => inProjectOf(r, ps));
  expect(rows.map((s) => s.projectId)).toEqual(['web', 'api', undefined]);
  expect(inProjectOf(raw[0] as SessionRow, ps)).toBe(rows[0]);
  // the same projects again (a new list, same answer): the same row object
  const again = projectList(
    [
      { id: 'web', body: { path: '/w/web' } },
      { id: 'api', body: { path: '/w/api' } },
    ],
    ['api'],
  );
  expect(inProjectOf(raw[0] as SessionRow, again)).toBe(rows[0]);
  const keyed = rows.map((s) => ({ key: `p:${s.id}`, s }));
  const ids = (project: string): string[] =>
    Object.values(sections(keyed as never, { project }))
      .flat()
      .map((e) => (e as { s?: SessionRow }).s?.id ?? '')
      .filter(Boolean)
      .sort();
  expect(ids('web')).toEqual(['a']);
  expect(ids('all')).toEqual(['a', 'b', 'c']);
});

// The owner (2026-12-11): "also check when a task ran on multiple projects". The server names a task's other folders
// (`dirs`) by path and ship's other repos (`also`) by name, never by project id: the filter missed the task under them.
test('a_task_that_also_works_in_another_project_is_listed_under_both_and_its_row_carries_both', () => {
  const ps = projectList(
    [
      { id: 'web', body: { path: '/w/web', color: 'teal' } },
      { id: 'api', body: { path: '/w/api', color: 'rose' } },
    ],
    [],
  );
  const both = flatSession({ id: 'a', title: 'a', state: 'review', agent: 'claude', created_at: 1, updated_at: 2, body: { cwd: '/w/web', dirs: ['/w/api'] }, summary: { status: 'done', preview: '' } } as unknown as SessionRow);
  const shipped = flatSession({ id: 'b', title: 'b', state: 'review', agent: 'claude', created_at: 1, updated_at: 2, body: { cwd: '/w/web' }, summary: { status: 'done', preview: '', also: [{ project: 'api', branch: 'x' }] } } as unknown as SessionRow);
  const rows = [both, shipped, row('c', '/w/web')].map((r) => inProjectOf(r, ps));
  expect(rows[0]?.places).toEqual([
    { id: 'web', name: 'web', color: 'teal' },
    { id: 'api', name: 'api', color: 'rose' },
  ]);
  expect(rows[1]?.places?.map((p) => p.id)).toEqual(['web', 'api']);
  // one project: no places, and the same row on the next pass
  expect(rows[2]?.places).toBeUndefined();
  expect(inProjectOf(both, ps)).toBe(rows[0]);
  const keyed = rows.map((s) => ({ key: `p:${s.id}`, s }));
  const ids = (project: string): string[] =>
    Object.values(sections(keyed as never, { project }))
      .flat()
      .map((e) => (e as { s?: SessionRow }).s?.id ?? '')
      .filter(Boolean)
      .sort();
  expect(ids('api')).toEqual(['a', 'b']);
  expect(ids('web')).toEqual(['a', 'b', 'c']);
});

test('a_row_from_a_sandbox_says_sandbox_in_the_machines_slot_and_one_from_this_wisp_says_nothing', async () => {
  const ms = machinesByPeer([
    { id: 'h:m1', body: { peer: 'sbx1', name: 'Sandbox fix the login', data: { sandbox: 'a1' } } },
    { id: 'h:m2', body: { peer: 'studio', name: 'Studio' } },
    { id: 'h:m3', body: { peer: null, name: 'Not answered yet' } },
  ]);
  expect([...ms.keys()]).toEqual(['m1', 'm2']);
  const r = row('a', '/root/code/web');
  const boxed = onMachine(r, ms.get('m1'));
  expect(onMachine(r, ms.get('m1'))).toBe(boxed);
  expect(onMachine(r, undefined)).toBe(r);
  const ctx = { split: false, open: false, swipes: false, here: 'This Mac', sandbox: 'Sandbox', agents: new Map() } as never;
  expect(runOf(boxed, ctx)).toMatchObject({ where: 'Sandbox', sandbox: true, remote: true });
  expect(runOf(onMachine(r, ms.get('m2')), ctx)).toMatchObject({ where: 'Studio', remote: true });
  expect(runOf(r, ctx)).toMatchObject({ where: 'This Mac', remote: false });
});

// R3-10: the phone's All computers showed the Mac's rows beside the cloud's with nothing saying which was which: every
// other computer the client reaches is a machine by its name, so its rows say where they run
test('a_row_from_another_computer_the_phone_reaches_says_where_it_runs', () => {
  const ms = withPeers(machinesByPeer([]), ['cloud', 'mac'], 'cloud', (p) => (p === 'mac' ? 'Mokhless-MacBook-Pro' : ''));
  expect([...ms.keys()]).toEqual(['mac']);
  expect(ms.get('mac')?.name).toBe('Mokhless-MacBook-Pro');
  const s = onMachine(flatSession({ id: 's1', title: 'x', state: 'review', agent: 'claude' } as never), ms.get('mac'));
  const run = runOf(s, { here: 'Your cloud wisp', agents: new Map(), named: () => undefined } as never);
  expect(run?.where).toBe('Mokhless-MacBook-Pro');
  expect(run?.remote).toBe(true);
  // a machine the open wisp already knows keeps its own name
  const known = withPeers(new Map([['mac', { id: 'mac', name: 'Studio' }]]), ['mac'], 'cloud', () => 'other');
  expect(known.get('mac')?.name).toBe('Studio');
});
