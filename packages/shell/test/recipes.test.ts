// New task's Recipes row (v1 renderLaunchRecipes, F-comp-37): the picked project's recipes and the ones tied to none;
// the rest counted as elsewhere.
import { expect, test } from 'vitest';
import { createRoot } from 'solid-js';
import type { ShellContext } from '../src/contract.ts';
import { recipeLabel, recipesAt, useRecipes, type RecipeRow } from '../src/frame/recipes.ts';

test('the recipes row lists the picked projects recipes and counts the rest_v1_launch_recipes', () => {
  const all = [
    { name: 'Prepare release {version}', prompt: 'Release {version}' },
    { name: 'Fix lint', prompt: 'fix lint', project: '/code/app' },
    { name: 'Docs', prompt: 'docs', project: '/code/site' },
  ];
  expect(recipesAt(all, '/code/app').list.map((r) => r.name)).toEqual(['Prepare release {version}', 'Fix lint']);
  expect(recipesAt(all, '/code/app').elsewhere).toBe(1);
  expect(recipesAt(all, undefined)).toEqual({ list: [all[0]], elsewhere: 2 });
  expect(recipesAt([], '/x')).toEqual({ list: [], elsewhere: 0 });
});

// audit D11: a v1 recipe "Run tests" is the task `run-tests`; its chip reads its title, v1's own words
test('a_recipes_chip_reads_its_title_else_its_name_audit_d11', () => {
  expect(recipeLabel({ name: 'run-tests', title: 'Run tests', prompt: 'x' })).toBe('Run tests');
  expect(recipeLabel({ name: 'Fix-lint', prompt: 'x' })).toBe('Fix-lint');
  expect(recipeLabel({ name: 'a', title: '  ', prompt: 'x' })).toBe('a');
});

// A recipe saved from + New (or edited, removed) showed on New task only after a reload: the row read
// `automations.tasks` once per Home. It now watches wisp.automations' recipes topic passively and reads the list
// again when a patch lands in `automations_task`.
test('a_recipe_saved_while_home_shows_appears_without_a_reload', async () => {
  let rows: unknown[] = [];
  const listeners = new Set<(v: unknown[]) => void>();
  const table = { get: () => rows, subscribe: (l: (v: unknown[]) => void) => (listeners.add(l), () => listeners.delete(l)) };
  let saved: RecipeRow[] = [];
  const watched: string[] = [];
  const asked: string[] = [];
  const scope = { child: () => ({ dispose: () => undefined }) };
  const shell = {
    t: (k: string) => k,
    navigate: () => undefined,
    client: {
      scope,
      peers: { watch: (p: string, topic: string, _s: unknown, o: { passive?: boolean }) => watched.push(`${p} ${topic} ${o.passive === true}`) },
      entities: { list: () => table },
      commands: { run: async (_c: unknown, a: { peer: string }) => (asked.push(a.peer), saved) },
    },
  } as unknown as ShellContext;
  const until = async (ok: () => boolean): Promise<void> => {
    const end = performance.now() + 5_000;
    while (!ok() && performance.now() < end) await new Promise((r) => setTimeout(r, 0));
  };
  await createRoot(async (dispose) => {
    const r = useRecipes(shell, () => 'local', () => '/code/app');
    await until(() => asked.length === 1);
    expect(watched).toEqual(['local plugin:wisp.automations:tasks true']);
    expect(r.items()).toEqual([]);
    saved = [{ name: 'Fix lint', prompt: 'fix lint', project: '/code/app' }];
    rows = [{ id: 'Fix lint' }];
    for (const l of listeners) l(rows);
    await until(() => r.items().length === 1);
    expect(r.items().map((i) => i.label)).toEqual(['Fix lint']);
    expect(asked).toEqual(['local', 'local']);
    dispose();
  });
});
