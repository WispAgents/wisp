// The Space tab's sums (ADR-0144): the disk bar's parts and the warning on top.
import { expect, test } from 'vitest';
import type { BuildGroup, MachineSnapshot } from '../src/types.ts';
import { alertOf, diskParts, goingView, groupFolders, stepWindow } from '../src/view.ts';

const GB = 1024 ** 3;
const t = (k: string, v?: Readonly<Record<string, string | number>>): string => `${k}${v ? ` ${Object.values(v).join(' ')}` : ''}`;

function snap(free: number, build: BuildGroup | null, floor: number | null = 15, mem = 50): MachineSnapshot {
  return {
    id: 'this',
    at: 1,
    platform: 'darwin',
    mem: { freePct: mem, total: 24 * GB, per: 'footprint', pressure: null },
    cpu: { pct: 10, cores: 8 },
    disk: { free, total: 1000 * GB, worktrees: 140 * GB, reclaimable: build?.bytes ?? 0 },
    guard: { floor, ceiling: 200 },
    reclaim: build ? [build] : [],
  } as unknown as MachineSnapshot;
}

const group: BuildGroup = {
  kind: 'build',
  count: 2,
  bytes: 125 * GB,
  ids: ['task-1'],
  leftovers: ['wisp-8fb6'],
  folders: [
    { id: 'wisp-8fb6', title: 'wisp-8fb6', bytes: 120 * GB, leftover: true, only: 580 },
    { id: 'task-1', title: 'Fix the list', bytes: 5 * GB, leftover: false },
  ],
};

test('the_disk_bar_is_build_output_then_wisps_other_folders_then_everything_else_and_the_track_is_free', () => {
  const parts = diskParts(snap(140 * GB, group), t as never);
  expect(parts.map((p) => [p.key, Math.round(p.value * 1000)])).toEqual([
    ['build', 125],
    ['wisp', 15],
    ['other', 720],
  ]);
  // no build output: the part isn't drawn
  expect(diskParts(snap(140 * GB, null), t as never).map((p) => p.key)).toEqual(['wisp', 'other']);
});

test('the_warning_says_the_disk_first_and_offers_the_build_output_then_memory_under_the_floor', () => {
  expect(alertOf(snap(8 * GB, group))).toEqual({ kind: 'disk', free: 8 * GB, build: 125 * GB });
  expect(alertOf(snap(8 * GB, null))).toEqual({ kind: 'disk', free: 8 * GB, build: 0 });
  expect(alertOf(snap(140 * GB, group))).toBeUndefined();
  expect(alertOf(snap(140 * GB, group, 15, 9))).toEqual({ kind: 'memory', free: 9 });
  expect(alertOf(snap(140 * GB, group, null, 9))).toBeUndefined();
});

const folders = [
  { id: 'a', title: 'Fix the list', bytes: 3 * GB },
  { id: 'b', title: 'wisp-old', bytes: 2 * GB },
  { id: 'c', title: 'Sandbox seed', bytes: GB },
];

test('a_removed_group_ticks_its_folders_off_and_counts_what_is_left', () => {
  // clicked, the clean-up not at it yet: everything waits
  const start = goingView(folders, null, false, false);
  expect(start.folders.map((f) => f.state)).toEqual(['wait', 'wait', 'wait']);
  expect([start.seen, start.ended, start.left, start.leftBytes]).toEqual([false, false, 3, 6 * GB]);
  // one went, one going now (another group's folder 'x' went too: not ours)
  const mid = goingView(folders, { done: 2, total: 4, now: 'b', finished: ['x', 'a'], kept: [] }, false, false);
  expect(mid.folders.map((f) => f.state)).toEqual(['done', 'now', 'wait']);
  expect([mid.seen, mid.ended, mid.left, mid.leftBytes, mid.freedBytes]).toEqual([true, false, 2, 3 * GB, 3 * GB]);
  // one stayed (a task took it back): the group ends once none is left
  const end = goingView(folders, { done: 4, total: 4, now: null, finished: ['x', 'a', 'c'], kept: ['b'] }, true, false);
  expect(end.folders.map((f) => f.state)).toEqual(['done', 'kept', 'done']);
  expect([end.ended, end.freed, end.freedBytes, end.kept]).toEqual([true, 2, 4 * GB, 1]);
});

test('a_removed_group_ends_when_its_clean_up_is_over_or_a_new_sample_no_longer_lists_it', () => {
  // seen before, and the clean-up's record is gone: it ended, the folders it didn't keep went
  const over = goingView(folders, null, true, false);
  expect([over.ended, over.freed]).toEqual([true, 3]);
  // never seen (it ran between two snapshots), and the next sample has no such group: ended too
  expect(goingView(folders, null, false, true).ended).toBe(true);
  // never seen and still listed: it hasn't started
  expect(goingView(folders, null, false, false).ended).toBe(false);
  // another group's clean-up runs: ours waits
  expect(goingView(folders, { done: 0, total: 5, now: 'x' }, false, false).folders.every((f) => f.state === 'wait')).toBe(true);
});

test('a_long_folder_list_shows_the_last_few_gone_the_one_going_and_the_next_then_how_many_more', () => {
  const rows = Array.from({ length: 12 }, (_, i) => ({ id: i, state: i < 5 ? 'done' : i === 5 ? 'now' : 'wait' }));
  const w = stepWindow(rows);
  expect(w.shown.map((r) => r.id)).toEqual([2, 3, 4, 5, 6, 7]);
  expect(w.more).toBe(4);
  // near the end it keeps six lines, ending on the last
  const late = stepWindow(rows.map((r, i) => ({ ...r, state: i < 11 ? 'done' : 'now' })));
  expect(late.shown.map((r) => r.id)).toEqual([6, 7, 8, 9, 10, 11]);
  expect(late.more).toBe(0);
  // short lists show whole
  expect(stepWindow(rows.slice(0, 4)).shown).toHaveLength(4);
});

test('a_group_from_an_older_row_lists_its_ids_as_folders', () => {
  expect(groupFolders({ ids: ['t1'] })).toEqual([{ id: 't1', title: 't1', bytes: 0 }]);
  expect(groupFolders({ ids: ['a'], folders })).toBe(folders);
});
