// `/<recipe>` in New task's box (owner 2026-12-04: the New recipe dialog names a recipe `/Release`, so typing it must run
// it): which recipe the text names, the values its words give the fields, and the / menu's rows.
import { expect, test } from 'vitest';
import { recipeItems, slashRecipe, words } from '../src/slash.ts';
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
