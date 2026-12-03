// Done asks about the worktree: which tasks this client marked done, what the setting does with the
// folders, and what the dialog says (src/done.ts, src/view.ts).
import { describe, expect, it } from 'vitest';
import type { EntityKey, PendingInfo, PeerId } from '@wisp/client';
import { undone, hasFiles, heading, holdsWork, initiallyOpen, initiallyTicked, losesOf, newlyDone, outcome, planDone, removal, removeButton, rowStatus, stateOf, withSizes } from '../src/done.ts';
import { t } from '../src/i18n.ts';
import { onDoneOf, sandboxRow, settingPeer, split, type TaskSandbox } from '../src/done-sandbox.ts';
import type { DoneFolder } from '../src/types.ts';
import { doneTitle, parseDone } from '../src/view.ts';

const peer = 'home' as PeerId;
const key = (id: string): EntityKey => `home:${id}` as EntityKey;
const done = (mid: string, id: string, value = 'done'): PendingInfo => ({ mid, peer, ops: [{ e: 'session', id: key(id), op: 'patch', ops: [{ op: 'replace', path: '/state', value }] }] });
const folder = (path: string, over: Partial<DoneFolder> = {}): DoneFolder => ({ path, task: 'lead', title: 'Fix', own: true, branch: `wisp/${path}`, size: null, only: 0, uncommitted: 0, unpushed: 0, pr: null, kept: false, ...over });

describe('which tasks this client just marked done', () => {
  it('a new Done patch asks once; a reopen, another kind or a command seen before does not', () => {
    const seen = new Set<string>(['old']);
    expect(newlyDone([done('old', 'a'), done('m1', 'b'), done('m2', 'c', 'review'), { mid: 'm3', peer, ops: [{ e: 'worktrees.item', id: key('d'), op: 'patch', ops: [{ op: 'replace', path: '/state', value: 'done' }] }] }], seen)).toEqual([key('b')]);
    expect(newlyDone([done('m1', 'b')], seen), 'the same command again (its ack) asks nothing').toEqual([]);
    // Mark every run done: one command per run, one question per run
    expect(newlyDone([done('r1', 'x'), done('r2', 'y')], seen)).toEqual([key('x'), key('y')]);
  });
});

describe('what the setting does', () => {
  const clean = folder('/a');
  const dirty = folder('/b', { only: 2, uncommitted: 2 });
  const unknown = folder('/c', { only: null, uncommitted: null });

  it('ask shows every row, remove takes the clean ones and asks about the rest, keep pins them all', () => {
    expect(planDone('ask', [clean, dirty])).toEqual({ keep: [], remove: [], ask: [clean, dirty], only: false });
    expect(planDone('remove', [clean, dirty, unknown])).toEqual({ keep: [], remove: ['/a'], ask: [dirty, unknown], only: true });
    expect(planDone('remove', [clean])).toEqual({ keep: [], remove: ['/a'], ask: [], only: false });
    expect(planDone('keep', [clean, dirty])).toEqual({ keep: ['/a', '/b'], remove: [], ask: [], only: false });
    expect(planDone('ask', [])).toEqual({ keep: [], remove: [], ask: [], only: false });
  });

  it('a folder git can’t read holds work; clean rows start ticked', () => {
    expect([clean, dirty, unknown].map(holdsWork)).toEqual([false, true, true]);
    expect(initiallyTicked([clean, dirty, unknown])).toEqual(['/a']);
  });
});

describe('what a row says', () => {
  const said = (f: DoneFolder): string => {
    const s = stateOf(f);
    return t(s.key, s.vars);
  };
  it('the first state that applies', () => {
    expect(said(folder('/a', { only: null }))).toBe('Can’t read it');
    expect(said(folder('/a', { only: 3, uncommitted: 3 }))).toBe('3 uncommitted files');
    expect(said(folder('/a', { only: 1, uncommitted: 0 }))).toBe('Commits off its branch');
    expect(said(folder('/a', { pr: { number: 9, url: '', state: 'OPEN' } }))).toBe('PR #9 open');
    expect(said(folder('/a', { pr: { number: 9, url: '', state: 'MERGED' } }))).toBe('PR #9 merged');
    expect(said(folder('/a', { unpushed: 1 }))).toBe('1 commit not pushed');
    expect(said(folder('/a'))).toBe('Clean');
    expect(stateOf(folder('/a', { only: 1 })).warn).toBe(true);
  });
  it('what ticking one holding work loses', () => {
    const l = (f: DoneFolder): string | undefined => {
      const s = losesOf(f);
      return s && t(s.key, s.vars);
    };
    expect(l(folder('/a'))).toBeUndefined();
    expect(l(folder('/a', { only: 1, uncommitted: 1 }))).toBe('1 uncommitted file will be lost');
    expect(l(folder('/a', { only: 1, uncommitted: 0 }))).toBe('Its commits off the branch will be lost');
    expect(l(folder('/a', { only: null }))).toBe('Git can’t read it: what’s in it may be lost');
  });
  it('row_says_one_short_status_at_its_right_warning_once_remove_would_lose_it', () => {
    // r330 #9: the row said "1 uncommitted file will be lost" under the branch and "1 uncommitted file" beside it
    const r = (f: DoneFolder, ticked: boolean): [string, boolean, string | undefined] => {
      const s = rowStatus(f, ticked);
      return [t(s.key, s.vars), s.warn, s.tip && t(s.tip.key, s.tip.vars)];
    };
    const dirty = folder('/a', { only: 1, uncommitted: 1 });
    expect(r(dirty, false)).toEqual(['1 uncommitted file', false, undefined]);
    expect(r(dirty, true)).toEqual(['1 uncommitted file', true, '1 uncommitted file will be lost']);
    expect(r(folder('/a', { only: null }), true)).toEqual(['Can’t read it', true, 'Git can’t read it: what’s in it may be lost']);
    // a clean one says its state, ticked or not, and never warns
    expect(r(folder('/a'), true)).toEqual(['Clean', false, undefined]);
    expect(r(folder('/a', { pr: { number: 9, url: '', state: 'OPEN' } }), false)).toEqual(['PR #9 open', false, undefined]);
  });
});

describe('the dialog', () => {
  const clean = folder('/a');
  const dirty = folder('/b', { only: 2, uncommitted: 2, own: false, task: 'job', title: 'Job' });

  it('its title and line, from the params and then the rows', () => {
    expect(doneTitle(parseDone({ key: 'home:t1', n: 1 }))).toBe('Remove its worktree?');
    expect(doneTitle(parseDone({ key: 'home:t1', n: 3 }))).toBe('Remove its 3 worktrees?');
    expect(doneTitle(parseDone({ key: 'home:t1', n: 2, only: true }))).toBe('These worktrees hold work');
    expect(() => parseDone({ n: 1 })).toThrow();
    const h = heading([clean, dirty], false);
    expect(t(h.hint.key, h.hint.vars)).toContain('The one holding work goes only if you tick it.');
    expect(heading([clean], false).hint.key).toBe('worktrees.folders.hint');
  });

  it('Remove counts the ticked rows, turns red on one holding work, and forces only those', () => {
    const b = (ticked: string[]) => {
      const r = removeButton([clean, dirty], ticked);
      return { label: t(r.label.key, r.label.vars), danger: r.danger, disabled: r.disabled };
    };
    expect(b([])).toEqual({ label: 'Remove', danger: false, disabled: true });
    expect(b(['/a'])).toEqual({ label: 'Remove', danger: false, disabled: false });
    expect(b(['/a', '/b'])).toEqual({ label: 'Remove 2', danger: true, disabled: false });
    expect(removal([clean, dirty], ['/b', '/a', '/elsewhere'])).toEqual({ remove: ['/a', '/b'], force: ['/b'] });
  });

  it('the toast says what went and how much, or what was kept and why', () => {
    const sized = withSizes([clean, dirty], [{ ...clean, size: 2048 }]);
    expect(sized.map((f) => f.size)).toEqual([2048, null]);
    const ok = outcome({ removed: ['/a'], kept: [], failed: [] }, sized);
    expect(ok?.tone).toBe('success');
    expect(ok && t(ok.said.key, { ...ok.said.vars, size: '2 KB' })).toBe('Removed 1 folder · 2 KB');
    const bad = outcome({ removed: [], kept: [], failed: [{ path: '/b', error: 'It’s in use.' }] }, sized);
    expect(bad && t(bad.said.key, bad.said.vars)).toBe('Kept “Job”: It’s in use.');
    expect(outcome({ removed: [], kept: ['/a'], failed: [] }, sized)).toBeUndefined();
  });
});

// audit E #9: Mark done opened "Remove its worktree?" beside the toast's Undo; Undo put the task back, and the dialog
// stayed, its Remove ready to take the reopened task's folder. The question goes once the task isn't done.
describe('the question follows the task', () => {
  it('a_task_undone_takes_its_worktree_question_with_it', () => {
    expect(undone({ state: 'done' })).toBe(false);
    expect(undone({ state: 'review' }), 'Undo put it back').toBe(true);
    expect(undone({ state: 'running' })).toBe(true);
    expect(undone(undefined), 'not loaded yet (a dialog restored from the URL): no answer, keep asking').toBe(false);
  });
});

describe('the files a row holding work lists', () => {
  const files = (n: number): NonNullable<DoneFolder['files']> => Array.from({ length: n }, (_, i) => ({ path: `src/f${i}.ts`, xy: '.M' }));
  it('only_row_with_uncommitted_files_starts_open_several_wait_for_their_toggle', () => {
    const a = folder('/a', { only: 2, uncommitted: 2, files: files(2) });
    const b = folder('/b', { only: 1, uncommitted: 1, files: files(1) });
    const clean = folder('/c');
    const off = folder('/d', { only: 1, uncommitted: 0 }); // commits off its branch: no files to list
    expect(initiallyOpen([a, clean, off])).toEqual(['/a']);
    expect(initiallyOpen([a, b, clean])).toEqual([]);
    expect(initiallyOpen([clean, off])).toEqual([]);
    expect([a, clean, off, folder('/e', { only: null, uncommitted: null })].map(hasFiles)).toEqual([true, false, false, false]);
  });
});

describe('a task’s sandbox in the same question', () => {
  const sb = (holds: boolean | null, over: Partial<TaskSandbox> = {}): TaskSandbox => ({ machine: 'm1', sandbox: 'sb1', name: 'Sandbox app', owner: 'task', state: 'online', holds, ...over });
  const said = (f: DoneFolder): string => {
    const s = stateOf(f);
    return t(s.key, s.vars);
  };

  it('a sandbox is a row: clean ones start ticked, one holding work or that couldn’t be asked doesn’t', () => {
    const clean = sandboxRow(sb(false), 't1');
    const unpushed = sandboxRow(sb(true, { machine: 'm2', uncommitted: 0 }), 't1');
    const dirty = sandboxRow(sb(true, { machine: 'm3', uncommitted: 3 }), 't1');
    const unknown = sandboxRow(sb(null, { machine: 'm4' }), 't1');
    expect(clean.path).toBe('sandbox:m1');
    expect(clean.sandbox).toEqual({ machine: 'm1', judges: false });
    expect([clean, unpushed, dirty, unknown].map(holdsWork)).toEqual([false, true, true, true]);
    expect(initiallyTicked([clean, unpushed, dirty, unknown])).toEqual(['sandbox:m1']);
    expect([clean, unpushed, dirty, unknown].map(said)).toEqual(['Clean', 'Changes not pushed', '3 uncommitted files', 'Couldn’t reach it']);
    const loses = (f: DoneFolder): string | undefined => {
      const l = losesOf(f);
      return l && t(l.key, l.vars);
    };
    expect([clean, unpushed, dirty, unknown].map(loses)).toEqual([undefined, 'Its changes that weren’t pushed will be lost', '3 uncommitted files will be lost', 'Couldn’t ask it: what’s in it may be lost']);
    expect(sandboxRow(sb(false, { owner: 'judges' }), 't1').sandbox?.judges).toBe(true);
  });

  it('the setting takes clean sandboxes with clean folders; Keep pins only folders; what goes where splits by row', () => {
    const f = folder('/a');
    const s1 = sandboxRow(sb(false), 't1');
    const s2 = sandboxRow(sb(true, { machine: 'm2' }), 't1');
    const plan = planDone('remove', [f, s1, s2]);
    expect(plan.remove).toEqual(['/a', 'sandbox:m1']);
    expect(plan.ask).toEqual([s2]);
    expect(split(plan.remove, [f, s1, s2])).toEqual({ folders: ['/a'], machines: ['m1'] });
    // a sandbox has no pin: Keep sends only the folders
    expect(split(planDone('keep', [f, s1]).keep, [f, s1])).toEqual({ folders: ['/a'], machines: ['m1'] });
    // a path that looks like a sandbox's but no row says so goes nowhere
    expect(split(['sandbox:zz'], [f])).toEqual({ folders: [], machines: [] });
  });

  it('a task in a sandbox answers by this client’s own setting, and Always do this writes it there', () => {
    expect(settingPeer('sbx', 'laptop', 1)).toBe('laptop');
    expect(settingPeer('sbx', 'laptop', 0)).toBe('sbx');
    expect(settingPeer('laptop', 'laptop', 1)).toBe('laptop');
    expect([onDoneOf('remove'), onDoneOf('keep'), onDoneOf('ask'), onDoneOf(undefined), onDoneOf(3)]).toEqual(['remove', 'keep', 'ask', 'ask', 'ask']);
  });

  it('the title and the line under it say a sandbox goes with what’s in it', () => {
    expect(doneTitle(parseDone({ key: 'home:t1', n: 1, sb: 1 }))).toBe('Delete its sandbox?');
    expect(doneTitle(parseDone({ key: 'home:t1', n: 3, sb: 1 }))).toBe('Remove its worktrees and sandbox?');
    expect(doneTitle(parseDone({ key: 'home:t1', n: 1, sb: 1, only: true }))).toBe('Its sandbox holds work');
    expect(doneTitle(parseDone({ key: 'home:t1', n: 2, sb: 5 }))).toBe('Delete its 2 sandboxes?');
    const s = sandboxRow(sb(false), 't1');
    expect(t(heading([s], false).hint.key)).toBe('A sandbox goes from your grid with everything in it. What it pushed stays.');
    expect(heading([folder('/a'), s], false).hint.key).toBe('worktrees.folders.hint.both');
  });
});
