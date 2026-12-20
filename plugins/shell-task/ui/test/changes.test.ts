// The Changes pane's model (side/changes.ts).
import { expect, test } from 'vitest';
import {
  LARGE_DIFF_ROWS,
  autoOpenable,
  defaultOpen,
  editedOutside,
  envState,
  filesOf,
  gitFiles,
  hasOutsideFolder,
  hunkOf,
  isOutsidePath,
  outsideFolder,
  revealedOf,
  seenMasked,
  setRevealed,
  worktreeDir,
  ofTask,
  type ChangeTurn,
} from '../src/side/changes.ts';

test('a task\'s turns become one diff per file, edits in turn order, kept lines as context', () => {
  const h = hunkOf('a\nb\nc\n', 'a\nB\nc\n');
  expect(h.lines.map((l) => `${l.kind}:${l.text}`)).toEqual(['ctx:a', 'del:b', 'add:B', 'ctx:c']);
  const turns: ChangeTurn[] = [
    { session_id: 's1', idx: 1, body: { changes: [{ file: 'math.js', op: 'modify', edits: [{ before: 'x\n', after: 'y\n' }] }] } },
    { session_id: 's1', idx: 0, body: { changes: [{ file: 'math.js', op: 'modify', edits: [{ before: 'a - b', after: 'a + b' }] }, { file: 'new.txt', op: 'add', edits: [{ before: '', after: 'hi\n' }] }] } },
    { session_id: 'other', idx: 0, body: { changes: [{ file: 'nope.js', edits: [] }] } },
    // where runtime keeps them today, with the absolute path it records
    { session_id: 's1', idx: 2, body: { ext: { 'wisp.runtime': { changes: [{ file: '/w/api/src/a.ts', op: 'modify', edits: [{ before: '1', after: '2' }] }] } } } },
  ];
  const files = filesOf(turns, 's1', '/w/api');
  expect(files.map((f) => [f.path, f.status, f.additions, f.deletions])).toEqual([['math.js', 'modified', 2, 2], ['new.txt', 'added', 1, 0], ['src/a.ts', 'modified', 1, 1]]);
  expect(files[0]?.hunks[0]?.lines.map((l) => l.text)).toEqual(['a - b', 'a + b']); // the first turn's edit first
  expect(files[1]?.oldPath).toBeNull();
  // macOS: the change was recorded under /private/tmp, the task's folder is /tmp
  expect(filesOf([{ session_id: 's', idx: 0, body: { changes: [{ file: '/private/tmp/p/math.js', edits: [] }] } }], 's', '/tmp/p')[0]?.path).toBe('math.js');
});

test('git\'s diff against the base reads as the kit\'s: a hunk per run of rows, a gap starts the next', () => {
  const files = gitFiles({ base: 'main', at: 'abc', body: { kind: 'inline', files: [{ path: 'math.js', status: 'M', add: 1, del: 1, binary: false, rows: [
    { op: ' ', text: 'export function add(a, b) {', a: 1, b: 1 },
    { op: '-', text: '  return a - b;', a: 2 },
    { op: '+', text: '  return a + b;', b: 2 },
    { op: '…', count: 40 },
    { op: ' ', text: '}', a: 43, b: 43 },
  ] }, { path: 'new.txt', status: 'A', add: 1, del: 0, binary: false, rows: [{ op: '+', text: 'hi', b: 1 }] }] } });
  expect(files?.map((f) => [f.path, f.status, f.hunks.length])).toEqual([['math.js', 'modified', 2], ['new.txt', 'added', 1]]);
  expect(files?.[0]?.hunks[0]?.lines.map((l) => `${l.kind}:${l.old ?? '-'}:${l.new ?? '-'}`)).toEqual(['ctx:1:1', 'del:2:-', 'add:-:2']);
  expect(files?.[0]?.hunks[1]?.oldStart).toBe(43);
  expect(gitFiles({ base: 'main', at: 'x', body: { kind: 'blob' } })).toBeNull();
});

test('F-page-41: a .env file git sent masked reads hidden; once revealed it stays shown for this task until Hide', () => {
  expect(envState({ path: '.env', masked: true }, new Set())).toBe('hidden');
  expect(envState({ path: 'src/a.ts' }, new Set())).toBeUndefined();
  // revealed: git sends it as it is (no `masked`), the line still says it's shown, with Hide
  const on = setRevealed('t1', '.env', true);
  expect(envState({ path: '.env' }, on)).toBe('shown');
  // per task, and kept for the tab's life: the pane opened again finds it
  expect(revealedOf('t1').has('.env')).toBe(true);
  expect(revealedOf('t2').size).toBe(0);
  const off = setRevealed('t1', '.env', false);
  expect(envState({ path: '.env', masked: true }, off)).toBe('hidden');
  expect(revealedOf('t1').size).toBe(0);
});

test('F-page-41: the edits wisp saw to a .env file (no git) read KEY=•••• until revealed; other files and masking off as they are', () => {
  const turns: ChangeTurn[] = [{ session_id: 's', idx: 0, body: { changes: [{ file: '/w/.env', op: 'modify', edits: [{ before: 'API_KEY=sk-1\n', after: 'API_KEY=sk-2\n' }] }, { file: '/w/a.ts', op: 'modify', edits: [{ before: 'K=1', after: 'K=2' }] }] } }];
  const text = (mask: (p: string) => boolean): string[] => filesOf(turns, 's', '/w', mask).flatMap((f) => f.hunks.flatMap((h) => h.lines.map((l) => `${f.path} ${l.kind}:${l.text}`)));
  expect(text((p) => seenMasked(p, true, new Set()))).toEqual(['.env del:API_KEY=••••', '.env add:API_KEY=•••• (changed)', 'a.ts del:K=1', 'a.ts add:K=2']);
  expect(text((p) => seenMasked(p, true, new Set(['.env'])))).toContain('.env add:API_KEY=sk-2');
  expect(text((p) => seenMasked(p, false, new Set()))).toContain('.env add:API_KEY=sk-2');
  expect(seenMasked('.env.example', true, new Set())).toBe(false);
});

test('ADR-0050: a revealed .env file the server sent masked shows each turn’s edits as Reveal brought them back', () => {
  const turns = [{ id: 't1', session_id: 's', idx: 0, body: { ext: { 'wisp.runtime': { changes: [{ file: '/w/.env', op: 'modify', edits: [{ before: 'K=••••', after: 'K=•••• (changed)' }] }] } } } }];
  const masked = filesOf(turns, 's', '/w');
  expect(masked[0]?.hunks.flatMap((h) => h.lines.map((l) => l.text))).not.toContain('K=sk-2');
  const shown = filesOf(turns, 's', '/w', () => false, (turn, file) => (turn === 't1' && file === '/w/.env' ? [{ before: 'K=sk-1', after: 'K=sk-2' }] : undefined));
  expect(shown[0]?.hunks.flatMap((h) => h.lines.map((l) => l.text))).toEqual(['K=sk-1', 'K=sk-2']);
  // still masked (not revealed): the server's copy is never asked for
  const hidden = filesOf(turns, 's', '/w', () => true, () => [{ before: 'K=sk-1', after: 'K=sk-2' }]);
  expect(JSON.stringify(hidden)).not.toContain('sk-');
});

// QA r1 #2: the Changes tab said "No changes yet" on a task whose agent edited and committed in a folder of its own
// (outside the task's worktree): git's diff of the worktree was empty and won over the edits wisp saw. Those outside the
// git folder show beside git's files; the ones inside stay git's (a revert or a commit there is git's to say).
test('edits_outside_the_tasks_folder_show_beside_gits_files', () => {
  const turns = [
    {
      session_id: 's',
      idx: 1,
      id: 't1',
      body: { ext: { 'wisp.runtime': { changes: [
        { file: '/Users/me/wisp-v2-dev-md/docs/dev.md', op: 'modify', edits: [{ before: 'a', after: 'a\nb' }] },
        { file: '/w/task/src/x.ts', op: 'modify', edits: [{ before: 'x', after: 'y' }] },
      ] } } },
    },
  ] as unknown as Parameters<typeof filesOf>[0];
  const seen = filesOf(turns, 's', '/w/task');
  expect(seen.map((f) => f.path)).toEqual(['/Users/me/wisp-v2-dev-md/docs/dev.md', 'src/x.ts']);
  expect(outsideFolder(seen).map((f) => f.path)).toEqual(['/Users/me/wisp-v2-dev-md/docs/dev.md']);
  expect(outsideFolder([{ path: 'C:\\w\\a.ts' }, { path: 'docs/a.md' }]).map((f) => f.path)).toEqual(['C:\\w\\a.ts']);
});

// audit 2026-11-19 (v1 GET /sessions/:id/changes): git diffs the task's worktree only. A task in place in the shared
// checkout counted 198 files, every session's and the user's own; v1 showed the edits wisp saw instead
test('git_reads_a_worktree_only_a_task_in_place_shows_the_edits_wisp_saw', () => {
  expect(worktreeDir({ path: '/w/wisp-1', cwd: '/w/wisp-1' })).toBe('/w/wisp-1');
  expect(worktreeDir({ cwd: '/w/wisp-2' })).toBe('/w/wisp-2');
  expect(worktreeDir(undefined), 'in place: no worktree, no git read').toBe('');
  expect(worktreeDir(null)).toBe('');
});

test('a_turn_belongs_to_its_task_by_the_bare_id_or_the_peers_key', () => {
  expect(ofTask('s1', 's1')).toBe(true);
  expect(ofTask('local:s1', 's1'), 'a synced row keyed by its peer').toBe(true);
  expect(ofTask('local:s11', 's1')).toBe(false);
  expect(ofTask(undefined, 's1')).toBe(false);
});

test('defaultOpen_opens_at_most_three_or_only_the_first_and_skips_generated_large_and_viewed', () => {
  const mk = (path: string, rows = 5, extra: { binary?: boolean; generated?: boolean } = {}) => ({
    path,
    binary: extra.binary ?? false,
    ...(extra.generated ? { generated: true } : {}),
    rows: Array.from({ length: rows }, () => ({ op: '+' })),
  });
  expect([...defaultOpen([mk('a.ts'), mk('b.ts'), mk('c.ts')], new Set())]).toEqual(['a.ts', 'b.ts', 'c.ts']);
  expect([...defaultOpen([mk('a.ts'), mk('b.ts'), mk('c.ts'), mk('d.ts')], new Set())]).toEqual(['a.ts']);
  // skips generated, >300-row, binary, empty, and viewed files
  const mixed = [
    mk('Cargo.lock', 10, { generated: true }),
    mk('huge.ts', LARGE_DIFF_ROWS + 1),
    mk('img.png', 0, { binary: true }),
    mk('seen.ts', 5),
    mk('first-real.ts', 12),
    mk('second.ts', 12),
    mk('third.ts', 12),
    mk('fourth.ts', 12),
  ];
  expect([...defaultOpen(mixed, new Set(['seen.ts']))]).toEqual(['first-real.ts']);
  expect([...defaultOpen([mk('Cargo.lock', 10, { generated: true }), mk('huge.ts', LARGE_DIFF_ROWS + 1)], new Set())]).toEqual([]);
  expect(autoOpenable(mk('ok.ts', LARGE_DIFF_ROWS), false)).toBe(true);
  expect(autoOpenable(mk('over.ts', LARGE_DIFF_ROWS + 1), false)).toBe(false);
  // a held file (rows not sent with the list) is sized by its changed lines until its rows come
  expect(autoOpenable({ path: 'h.ts', binary: false, rows: [], held: true, add: 10, del: 5 }, false)).toBe(true);
  expect(autoOpenable({ path: 'h.ts', binary: false, rows: [], held: true, add: LARGE_DIFF_ROWS, del: 1 }, false)).toBe(false);
});

test('hasOutsideFolder_and_include_filter_skip_worktree_files_when_git_already_has_them', () => {
  const insideOnly: ChangeTurn[] = [
    { session_id: 's', idx: 0, body: { changes: [{ file: '/w/task/src/a.ts', op: 'modify', edits: [{ before: '1', after: '2' }] }] } },
  ];
  expect(hasOutsideFolder(insideOnly, 's', '/w/task')).toBe(false);
  const withOutside: ChangeTurn[] = [
    ...insideOnly,
    { session_id: 's', idx: 1, body: { changes: [{ file: '/other/doc.md', op: 'modify', edits: [{ before: 'a', after: 'b' }] }] } },
  ];
  expect(hasOutsideFolder(withOutside, 's', '/w/task')).toBe(true);
  expect(filesOf(withOutside, 's', '/w/task', undefined, undefined, isOutsidePath).map((f) => f.path)).toEqual(['/other/doc.md']);
});

test('an edit outside the folder is seen from a stub turn too: its paths, without its edits', () => {
  const cwd = '/repo/wt';
  const stub = (files: string[]): ChangeTurn => ({ session_id: 's1', idx: 0, body: { stub: true, files } });
  const whole = (file: string): ChangeTurn => ({ session_id: 's1', idx: 1, body: { changes: [{ file, op: 'modify', edits: [{ before: 'a', after: 'b' }] }] } });
  // inside the folder: whole turns aren't needed with git's read in
  expect(editedOutside([stub(['/repo/wt/src/a.ts']), whole('/repo/wt/b.ts')], 's1', cwd)).toBe(false);
  // a stub that touched a file elsewhere (the agent's own worktree): its edits are needed
  expect(editedOutside([stub(['/repo/wt/a.ts', '/elsewhere/x.ts'])], 's1', cwd)).toBe(true);
  // a whole turn's change elsewhere
  expect(editedOutside([whole('/elsewhere/y.ts')], 's1', cwd)).toBe(true);
  // a stub's list is cut at 100 paths: a full one may hide a path outside
  expect(editedOutside([stub(Array.from({ length: 100 }, (_, i) => `/repo/wt/f${i}.ts`))], 's1', cwd)).toBe(true);
  // another task's turns don't count
  expect(editedOutside([{ ...stub(['/elsewhere/z.ts']), session_id: 's2' }], 's1', cwd)).toBe(false);
});
