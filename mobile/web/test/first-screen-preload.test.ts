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
