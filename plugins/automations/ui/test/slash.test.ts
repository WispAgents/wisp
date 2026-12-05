// `/<recipe>` in New task's box (owner 2026-12-04: the New recipe dialog names a recipe `/Release`, so typing it must run
// it): which recipe the text names, the values its words give the fields, and the / menu's rows.
import { expect, test } from 'vitest';
import type { PluginClient } from '@wisp/client';
import { forgetRecipes, recipeItems, recipeUnder, replyRecipeSource, runOver, slashRecipe, words } from '../src/slash.ts';
import { parseRun } from '../src/recipe.ts';

const RECIPES = [
  { name: 'Release', prompt: 'Bump to {version} on {branch}, then tag it.' },
  { name: 'Fix-lint', title: 'Fix lint', prompt: 'Run the linter and fix what it finds.' },
  { name: 'Triage', prompt: 'Look into {issue} and say what is wrong.' },
];

test('/name runs the recipe it names: as written, else ignoring case; not a command or plain text', () => {
  expect(slashRecipe('/Release 2.4.0 main', RECIPES)?.recipe.name).toBe('Release');
  expect(slashRecipe('/release 2.4.0 main', RECIPES)?.recipe.name).toBe('Release');
  expect(slashRecipe('/goal tests pass', RECIPES)).toBeNull();
  expect(slashRecipe('Release 2.4.0', RECIPES)).toBeNull();
  expect(slashRecipe('/', RECIPES)).toBeNull();
});

test('its words fill the fields in order, the last takes the rest, quotes hold words together', () => {
  expect(slashRecipe('/Release 2.4.0 main', RECIPES)).toMatchObject({ values: { version: '2.4.0', branch: 'main' }, words: ['2.4.0', 'main'], missing: [] });
  expect(slashRecipe('/Release "2.4.0 rc1" release/2.4', RECIPES)?.values).toEqual({ version: '2.4.0 rc1', branch: 'release/2.4' });
  expect(slashRecipe('/Triage the login page is blank on Safari', RECIPES)?.values).toEqual({ issue: 'the login page is blank on Safari' });
  expect(slashRecipe('/Triage "one quoted value"', RECIPES)?.values).toEqual({ issue: 'one quoted value' });
  expect(words(`a "two words" 'three more words' b`)).toEqual(['a', 'two words', 'three more words', 'b']);
});

test('a field left out is missing (the Run dialog asks for it, with the rest filled); a recipe with none runs as is', () => {
  expect(slashRecipe('/Release 2.4.0', RECIPES)).toMatchObject({ values: { version: '2.4.0' }, missing: ['branch'] });
  expect(slashRecipe('/Release', RECIPES)?.missing).toEqual(['version', 'branch']);
  expect(slashRecipe('/Fix-lint', RECIPES)).toMatchObject({ words: [], missing: [] });
  expect(parseRun({ name: 'Release', project: '', values: { version: '2.4.0', x: 3 } })).toEqual({ name: 'Release', project: '', values: { version: '2.4.0' } });
});

test('the / menu lists the recipes that match, the name’s start first, with the fields it takes and what it does', () => {
  const rows = recipeItems(RECIPES, 'li');
  expect(rows.map((r) => r.label)).toEqual(['/Fix-lint']);
  expect(recipeItems(RECIPES, 'i').map((r) => r.label)).toEqual(['/Fix-lint', '/Triage']);
  expect(recipeItems(RECIPES, 't').map((r) => r.label)).toEqual(['/Triage', '/Fix-lint']);
  const release = recipeItems(RECIPES, 'rel')[0];
  expect(release).toMatchObject({ value: '/Release', detail: '{version} {branch}', hint: 'Bump to {version} on {branch}, then tag it.', insert: '/Release ' });
  expect(recipeItems(RECIPES, 'fix')[0]?.insert).toBe('/Fix-lint');
  expect(recipeItems(RECIPES, 'fix')[0]).not.toHaveProperty('detail');
  // a word after the name: the menu steps aside so Enter sends what was typed
  expect(recipeItems(RECIPES, 'Release 2.4.0')).toEqual([]);
});

test('run from a task’s reply box: under that task, in its folder; else the project picked, else nothing laid over', () => {
  expect(runOver('/w', 'task-1')).toEqual({ over: { parentId: 'task-1', project: null } });
  expect(runOver('/w', undefined)).toEqual({ over: { project: '/w' } });
  expect(runOver('', undefined)).toEqual({});
  expect(parseRun({ name: 'Merge', project: '', parent: 'task-1' })).toEqual({ name: 'Merge', project: '', parent: 'task-1' });
  expect(parseRun({ name: 'Merge', project: '', parent: '' })).toEqual({ name: 'Merge', project: '' });
});

/** A plugin client that answers `automations.tasks` with `recipes` and records the rest. */
function fakeClient(recipes: readonly { name: string; prompt: string }[], made: { id?: string } | Error = { id: 'sub-1' }) {
  const runs: { id: string; args: Record<string, unknown> }[] = [];
  const went: unknown[] = [];
  const client = {
    home: 'laptop',
    navigate: (i: unknown) => void went.push(i),
    run: (cmd: { id: string }, args: Record<string, unknown>) => {
      runs.push({ id: cmd.id, args });
      if (cmd.id === 'automations.tasks') return Promise.resolve(recipes);
      return made instanceof Error ? Promise.reject(made) : Promise.resolve(made);
    },
  };
  return { client: client as unknown as PluginClient, runs, went };
}

const tick = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

test('/name in a reply box runs the recipe under the open task and opens it; other /words are the agent’s', async () => {
  const f = fakeClient([{ name: 'merge', prompt: 'Merge this task’s PR.' }, { name: 'review', prompt: 'Review {what}.' }]);
  // the menu reads the recipes once (every few seconds at most)
  replyRecipeSource.items('', { client: f.client, task: 'laptop:task-1', peer: 'laptop' });
  await tick();
  expect(recipeUnder('/compact', { client: f.client, task: 'laptop:task-1' })).toBe(false);
  expect(recipeUnder('/merge', { client: f.client, task: 'laptop:task-1' })).toBe(true);
  await tick();
  expect(f.runs.at(-1)).toMatchObject({ id: 'automations.task.run', args: { peer: 'laptop', name: 'merge', words: [], parent: 'task-1' } });
  expect(f.went.at(-1)).toEqual({ t: 'openTask', id: 'laptop:sub-1' });
  // a field left out: the Run dialog, for this task, with what was typed
  expect(recipeUnder('/review', { client: f.client, task: 'laptop:task-1' })).toBe(true);
  expect(f.went.at(-1)).toMatchObject({ t: 'openOverlay', overlay: { id: 'automations.run', params: { name: 'review', parent: 'task-1' } } });
  // a time picked: Send later keeps it; a task on another computer: not this wisp's recipes
  expect(recipeUnder('/merge', { client: f.client, task: 'laptop:task-1', launch: { at: 1 } })).toBe(false);
  expect(recipeUnder('/merge', { client: f.client, task: 'desk:task-9' })).toBe(false);
  expect(replyRecipeSource.items('', { client: f.client, task: 'desk:task-9', peer: 'desk' })).toEqual([]);
});

test('a refused reply-box run puts the text back', async () => {
  const f = fakeClient([{ name: 'merge', prompt: 'Merge it.' }], new Error('no'));
  forgetRecipes();
  replyRecipeSource.items('', { client: f.client, task: 'laptop:task-1', peer: 'laptop' });
  await tick();
  let back = '';
  expect(recipeUnder('/merge now', { client: f.client, task: 'laptop:task-1', restore: (t) => void (back = t) })).toBe(true);
  await tick();
  expect(back).toBe('/merge now');
});
