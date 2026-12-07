// The phone's first-screen preloads (first-screen-preload.ts): the named modules' chunks and what they import, never
// what the entry already loads, and a name no chunk heads fails the build rather than quietly preloading nothing.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { preloadsOf } from '../first-screen-preload.ts';

const ROOT = '/repo';
const chunk = (fileName: string, facade: string | null, imports: string[] = [], isEntry = false) => ({ type: 'chunk' as const, fileName, facadeModuleId: facade && `${ROOT}/${facade}`, imports, isEntry });
const bundle = {
  'assets/index.js': chunk('assets/index.js', 'mobile/web/src/main.tsx', ['assets/solid.js'], true),
  'assets/solid.js': chunk('assets/solid.js', null),
  'assets/PhoneNav.js': chunk('assets/PhoneNav.js', 'packages/shell/src/frame/PhoneNav.tsx', ['assets/root-mark.js', 'assets/solid.js']),
  'assets/root-mark.js': chunk('assets/root-mark.js', null, ['assets/dot.js']),
  'assets/dot.js': chunk('assets/dot.js', null),
  'assets/TaskList.js': chunk('assets/TaskList.js', 'plugins/shell-list/ui/src/ui/TaskList.tsx', ['assets/dot.js']),
  'assets/TaskView.js': chunk('assets/TaskView.js', 'packages/shell/src/frame/TaskView.tsx'),
  'index.css': { type: 'asset' as const },
};

test('a_named_modules_chunk_comes_with_everything_it_imports_but_the_entrys', () => {
  const files = preloadsOf(bundle, ['packages/shell/src/frame/PhoneNav.tsx', 'plugins/shell-list/ui/src/ui/TaskList.tsx'], ROOT);
  assert.deepEqual(files.sort(), ['assets/PhoneNav.js', 'assets/TaskList.js', 'assets/dot.js', 'assets/root-mark.js']);
  assert.ok(!files.includes('assets/solid.js'), 'the entry loads it already');
  assert.ok(!files.includes('assets/TaskView.js'), 'only what the first screen needs');
});

test('a_name_no_chunk_heads_fails_the_build', () => {
  assert.throws(() => preloadsOf(bundle, ['packages/shell/src/frame/PhoneNav.tsx', 'packages/ui/src/app/Gone.tsx'], ROOT), /Gone\.tsx/);
});

test('a_dynamic_entry_with_no_facade_counts_for_the_module_it_holds_a_plain_shared_chunk_does_not', () => {
  // the task list's chunk once its row menu loads later: it lends sections/wire to the menu's chunk, so it has no facade
  const shared = (fileName: string, ids: string[], isDynamicEntry: boolean, imports: string[] = []) => ({ ...chunk(fileName, null, imports), isDynamicEntry, moduleIds: ids.map((i) => `${ROOT}/${i}`) });
  const list = 'plugins/shell-list/ui/src/ui/TaskList.tsx';
  const b = { ...bundle, 'assets/TaskList.js': shared('assets/TaskList.js', ['plugins/shell-list/ui/src/model/wire.ts', list], true, ['assets/dot.js']) };
  assert.deepEqual(preloadsOf(b, [list], ROOT).sort(), ['assets/TaskList.js', 'assets/dot.js']);
  const merged = { ...bundle, 'assets/TaskList.js': shared('assets/common.js', [list], false) };
  assert.throws(() => preloadsOf(merged, [list], ROOT), /TaskList\.tsx/);
});
