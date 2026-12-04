// Save as recipe… (src/recipe.ts, v1 automations.js recipeParams / saveAsRecipe).
import { expect, test } from 'vitest';
import { draftOf, parseDraft, recipeBody, recipeKey, recipeName, recipeParams } from '../src/recipe.ts';

test('a prompt’s {fields} once each in order; the draft from a task and from view params_v1_save_as_recipe', () => {
  expect(recipeParams('Release {version}: bump {version}, tag {tag}; not { x } or {1x}')).toEqual(['version', 'tag']);
  expect(recipeParams('as written')).toEqual([]);
  expect(draftOf({ title: 'Ship the release', mode: 'edits', agent: 'codex' }, 'Prepare {version}')).toEqual({
    name: 'Ship the release',
    prompt: 'Prepare {version}',
    project: '',
    mode: 'edits',
    agent: 'codex',
    model: '',
    effort: '',
  });
  expect(parseDraft({ session: 'local:s1', name: 'X', prompt: '', mode: 7 })).toEqual({ name: 'X', prompt: '', project: '', mode: '', agent: '', model: '', effort: '', session: 'local:s1' });
});

test('Save as recipe… fills in a name the server takes, and Save keeps what the editor does not show_audit_A_tasks_7', () => {
  expect(recipeName('Victim E renamed')).toBe('Victim-E-renamed');
  expect(recipeName('  Add fix!  ')).toBe('Add-fix');
  expect(recipeName('release.v2_beta')).toBe('release.v2_beta');
  expect(recipeName('café crème')).toBe('café-crème');
  expect(recipeName('…')).toBe('');
  expect(recipeBody(draftOf({ title: 'Ship the release' }, 'x')).name).toBe('Ship-the-release');
  const base = { name: 'old', prompt: 'p', steps: ['then'], schedule: '0 9 * * *', project: '/a', mode: 'plan' };
  expect(recipeBody({ name: 'New name', prompt: 'q', project: '', mode: '' }, base)).toEqual({ name: 'New-name', title: 'New name', prompt: 'q', steps: ['then'], schedule: '0 9 * * *' });
  expect(recipeBody({ name: 'n', prompt: 'q', project: '/b', mode: 'auto', agent: 'codex' })).toEqual({ name: 'n', prompt: 'q', project: '/b', mode: 'auto', agent: 'codex' });
});

// A recipe named "Fix lint" in + New showed as "Fix-lint" on New task's chip, in Settings and in its run dialog: the
// editor saved only the key. The name as typed now goes as its title, which every place that shows a recipe reads.
test('a_recipe_keeps_its_name_as_typed_as_its_title', () => {
  expect(recipeBody({ name: 'Fix lint', prompt: 'p' })).toEqual({ name: 'Fix-lint', title: 'Fix lint', prompt: 'p' });
  expect(recipeBody({ name: '  Fix   lint ', prompt: 'p' })).toMatchObject({ name: 'Fix-lint', title: 'Fix lint' });
  // a name the key holds as is has no title, and an edit to one drops the old title
  expect(recipeBody({ name: 'triage', prompt: 'p' })).toEqual({ name: 'triage', prompt: 'p' });
  expect(recipeBody({ name: 'run-tests', prompt: 'p' }, { name: 'run-tests', title: 'Run tests', prompt: 'p' })).toEqual({ name: 'run-tests', prompt: 'p' });
  // an edit that leaves a v1 recipe's name as it opened keeps its key (`wisp run run-tests`) and its title
  expect(recipeKey('Run tests', 'Run tests', 'run-tests')).toBe('run-tests');
  expect(recipeBody({ name: 'Run tests', key: 'run-tests', prompt: 'p' }, { name: 'run-tests', title: 'Run tests', prompt: 'p' })).toEqual({ name: 'run-tests', title: 'Run tests', prompt: 'p' });
  // a renamed one, or a new one, is keyed from what was typed
  expect(recipeKey('Run all tests', 'Run tests', 'run-tests')).toBe('Run-all-tests');
  expect(recipeKey('Fix lint', '', undefined)).toBe('Fix-lint');
});
