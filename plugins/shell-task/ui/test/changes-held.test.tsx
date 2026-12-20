// Diffs on demand: the list's read sends rows up to ROWS_MAX (git.changes' rowsMax) and files past it come held; a
// held file opened near the screen reads its own rows (`only`), those opened together in one read, and draws them.
import { expect, test } from 'vitest';
import type { CommandDef } from '@wisp/client';
import { ChangesPane, ROWS_MAX, read } from '../src/side/ChangesPane.tsx';
import { useTask } from '../src/task-context.tsx';
import { mountTask, part, parts, until } from './helpers.tsx';

const ROWS = [
  { op: ' ', text: 'a', a: 1, b: 1 },
  { op: '-', text: 'b', a: 2 },
  { op: '+', text: 'B', b: 2 },
];

test('the_lists_read_asks_for_rows_up_to_rows_max_and_a_files_own_read_for_only_its_paths', () => {
  const base = { key: 'local:s1' as never, path: '/w/s1', base: 'origin/main', reveal: [] };
  expect(read.wire?.(base)).toMatchObject({ rowsMax: ROWS_MAX });
  const one = read.wire?.({ ...base, only: ['b.js', 'a.js'] }) as Record<string, unknown>;
  expect(one).toMatchObject({ only: ['b.js', 'a.js'] });
  expect('rowsMax' in one).toBe(false);
});

test('held_files_opened_together_read_their_rows_in_one_read_and_draw_them', async () => {
  const calls: Record<string, unknown>[] = [];
  const list = [
    { path: 'a.js', status: 'M', rows: ROWS },
    { path: 'big.js', status: 'M', rows: [], held: true },
    { path: 'moved.js', from: 'old.js', status: 'R', rows: [], held: true },
    { path: 'z.js', status: 'M', rows: ROWS },
  ];
  await mountTask({ sessionId: 's1', rows: {}, plugin: 'shell-task' }, () => {
    const task = useTask();
    (task as { task: unknown }).task = () => ({ id: 's1', title: 'T', summary: { worktree: { path: '/w/s1', baseRef: 'origin/main' } } });
    (task.client as { run: unknown }).run = (cmd: CommandDef<unknown, unknown>, args: Record<string, unknown>) => {
      if (cmd.id !== 'git.changes') return Promise.resolve(null);
      calls.push(args);
      const only = args['only'] as string[] | undefined;
      const files = (only ? list.filter((f) => only.includes(f.path)).map((f) => ({ ...f, rows: ROWS, held: false })) : list).map((f) => ({ ...f, add: 1, del: 1, binary: false, staged: false, unstaged: true }));
      return Promise.resolve({ base: 'origin/main', body: { kind: 'inline', files } });
    };
    return <ChangesPane />;
  });
  await until(() => parts('changes.file').length === 4);
  // past 3 files only the first opens by default (a.js, its rows sent); the held two are closed, openable, unasked
  expect(calls.length).toBe(1);
  const rowOf = (i: number) => parts('changes.file')[i]?.querySelector<HTMLButtonElement>('[data-kit="cx-row"]');
  expect(rowOf(1)?.disabled).toBe(false);
  // both opened in one go: one read for the two, the rename's old path with it
  rowOf(1)?.click();
  rowOf(2)?.click();
  await until(() => calls.length === 2);
  expect(calls[1]?.['only']).toEqual(['big.js', 'moved.js', 'old.js']);
  // their rows drawn where their places were kept
  await until(() => document.querySelectorAll('[data-kit="cx-wait"]').length === 0);
  expect(parts('changes.file').filter((f) => f.textContent?.includes('B')).length).toBe(3); // a.js, big.js, moved.js
  // closed and opened again: no second read
  rowOf(1)?.click();
  rowOf(1)?.click();
  await Promise.resolve();
  expect(calls.length).toBe(2);
  expect(part('changes.file')).not.toBeNull();
});
