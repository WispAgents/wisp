// A task's Resources line and card: its own slice of This computer's snapshot (its run's processes, what it left
// running, its folder), the line's words, and the commands it ran from its transcript.
import { expect, test } from 'vitest';
import type { MachineSnapshot } from '../src/types.ts';
import { stopTaskPids } from '../src/commands.ts';
import { commandsRan, cpuShare, resLine, resTip, taskRes } from '../src/task-res.ts';

const GB = 1024 ** 3;
const t = (k: string, v?: Readonly<Record<string, string | number>>): string => `${k}${v ? `(${Object.values(v).join(',')})` : ''}`;

const snap = {
  at: 1,
  mem: { total: 16 * GB, freePct: 50, pressure: null, per: 'rss' },
  cpu: { pct: 10, cores: 8 },
  disk: { free: 100 * GB, total: 500 * GB, worktrees: null, reclaimable: 0 },
  tasks: [
    {
      id: 't1',
      title: 'Fix',
      crew: null,
      rss: GB,
      cpu: 200,
      procs: 2,
      worktreeBytes: null,
      list: [
        { pid: 2, command: 'cargo build', rss: 0.75 * GB, cpu: 190, since: 0, root: false },
        { pid: 1, command: 'claude', rss: 0.25 * GB, cpu: 10, since: 0, root: true },
      ],
    },
  ],
  leftovers: [
    { pid: 9, command: 'vite', rss: GB, cpu: 0, task: 't1', since: 0 },
    { pid: 10, command: 'node x', rss: GB, cpu: 0, task: 'other', since: 0 },
  ],
  folders: [
    { id: 't1', bytes: 3 * GB, build: 2 * GB, busy: true },
    { id: 't2', bytes: GB, build: null, busy: false },
  ],
} as unknown as MachineSnapshot;

test('a_running_task_sums_its_run_and_what_it_left_running_never_another_tasks', () => {
  const r = taskRes(snap, 't1');
  expect(r?.procs.map((p) => p.pid)).toEqual([2, 1]);
  expect(r?.left.map((l) => l.pid)).toEqual([9]);
  expect(r?.rss).toBe(2 * GB);
  expect(cpuShare(r!)).toBe(0.25);
  expect(resLine(r!, t as never)).toBe('machine.res.mem(2.0 GB) · machine.res.cpu(25%) · machine.res.disk(3.0 GB)');
  expect(resTip(r!, t as never)).toBe('machine.res.left(1). machine.res.tip(3)');
});

test('a_finished_task_shows_only_its_folder_and_a_task_with_nothing_here_shows_no_line', () => {
  expect(resLine(taskRes(snap, 't2')!, t as never)).toBe('machine.res.disk(1.0 GB)');
  expect(taskRes(snap, 'nope')).toBeUndefined();
  expect(taskRes(undefined, 't1')).toBeUndefined();
});

test('the_commands_it_ran_are_its_turns_run_steps_newest_first_with_how_long_each_took', () => {
  const steps = [
    { seq: 1, turn_id: 'a', t: 100, body: { kind: 'tool', tool: 'run', label: 'Run the tests', detail: 'npm test', outAt: 3100 } },
    { seq: 2, turn_id: 'a', t: 200, body: { kind: 'read', label: 'x.ts' } },
    [{ seq: 3, turn_id: 'b', t: 300, body: { kind: 'tool', tool: 'run', label: 'cargo build --release', detail: 'cargo build --release' } }],
    { seq: 4, turn_id: 'z', t: 400, body: { kind: 'tool', tool: 'run', label: 'other task', detail: 'ls' } },
    { seq: 5, turn_id: 'a', t: 500, body: { kind: 'tool', tool: 'run', label: 'Reading a command’s output' } },
  ];
  const ran = commandsRan(steps, new Set(['a', 'b']), new Set(['b']));
  expect(ran.map((r) => [r.command, r.what, r.took, r.running])).toEqual([
    ['cargo build --release', null, null, true],
    ['npm test', 'Run the tests', 3000, false],
  ]);
});

test('stopping_a_tasks_processes_takes_them_off_its_run_and_left_behind_at_once', () => {
  const def = stopTaskPids('local' as never) as unknown as { optimistic: (base: unknown, a: { pids: number[] }) => unknown };
  const base = { peek: (e: string, id: string) => (e === 'machine.snapshot' && id === 'local:this' ? snap : undefined) };
  expect(def.optimistic(base, { pids: [2, 9] })).toEqual([
    { e: 'machine.snapshot', id: 'local:this', op: 'patch', ops: [{ op: 'remove', path: '/tasks/0/list/0' }, { op: 'remove', path: '/leftovers/0' }] },
  ]);
  expect(def.optimistic(base, { pids: [404] })).toEqual([]);
});
