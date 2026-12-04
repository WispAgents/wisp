// New task's Recipes row (v1 launcher.js renderLaunchRecipes, F-comp-37): the recipes (wisp.automations' declared
// tasks, `automations.tasks`) for the picked project and the ones tied to none, each a chip with its prompt as the
// tip and a "…" when it asks for fields. A click opens its run dialog (`automations.run`, never a launch outright);
// without wisp.automations the row says what it always did and the dialog isn't there. Read again as wisp.automations'
// recipes topic changes (one saved from + New, edited or removed), watched passively while Home shows, never polled.
import { createEffect, createMemo, createResource, onCleanup } from 'solid-js';
import { defineCommand, type Json, type PeerId } from '@wisp/client';
import type { LauncherRecipe } from '@wisp/ui';
import { useSignal } from '@wisp/ui/pure';
import type { ShellContext } from '../contract.ts';
import '../i18n/home.ts';

export interface RecipeRow {
  readonly name: string;
  /** its name as written ("Run tests", a v1 recipe's), when the name (a key) can't hold it (audit D11) */
  readonly title?: string;
  readonly prompt: string;
  readonly steps?: readonly string[];
  readonly project?: string;
}

/** the recipes' rows (`automations_task`), as wisp.automations publishes them */
const RECIPES_TOPIC = 'plugin:wisp.automations:tasks';

// quiet: read on every Home load; a peer without it (an older wisp) has no recipes, never an error toast (QA r2 phone #1)
export const list = defineCommand<{ peer: string }, RecipeRow[]>({ id: 'automations.tasks', owner: (a) => a.peer, wire: () => ({}), optimistic: 'none', pending: 'the recipes', quiet: true });

/** A recipe's chip: its title, else its name (audit D11: a v1 recipe "Run tests" read `run-tests`). */
export const recipeLabel = (r: RecipeRow): string => r.title?.trim() || r.name;

const asksFields = (r: RecipeRow): boolean => [r.prompt, ...(r.steps ?? [])].some((x) => /\{[A-Za-z_][\w-]*\}/.test(x));

/** The row's recipes for the project at `path` (undefined: No folder) and how many are elsewhere. */
export function recipesAt(all: readonly RecipeRow[], path: string | undefined): { list: RecipeRow[]; elsewhere: number } {
  const here = all.filter((r) => !r.project || r.project === path);
  return { list: here, elsewhere: all.length - here.length };
}

/** The row's chips, and the empty line's words (v1: "None for this project · 2 elsewhere"). */
export function useRecipes(shell: ShellContext, peer: () => string, path: () => string | undefined): { items: () => LauncherRecipe[]; empty: () => string } {
  createEffect(() => {
    const p = peer();
    if (!p) return;
    const scope = shell.client.scope.child(`recipes:${p}`);
    onCleanup(() => scope.dispose());
    shell.client.peers.watch(p as PeerId, RECIPES_TOPIC, scope, { passive: true });
  });
  // a new, edited or removed recipe lands as a patch to `automations_task`: the row reads the list again (it was
  // read once per Home, so a recipe saved from + New showed only after a reload)
  const rows = useSignal(shell.client.entities.list('automations_task'));
  let reads = 0;
  const at = createMemo(() => (rows(), ++reads));
  const [all] = createResource(
    () => (peer() ? `${peer()}\n${at()}` : undefined),
    (k) => shell.client.commands.run(list, { peer: k.slice(0, k.indexOf('\n')) }).catch(() => [] as RecipeRow[]),
  );
  const here = (): { list: RecipeRow[]; elsewhere: number } => recipesAt(all() ?? [], path());
  const open = (name: string): void =>
    shell.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'automations.run' as never, params: { name, project: path() ?? '' } as Json } });
  return {
    items: () =>
      here().list.map((r) => ({
        id: r.name,
        label: recipeLabel(r),
        title: r.prompt.replace(/\s+/g, ' ').slice(0, 200),
        fields: asksFields(r),
        act: { onClick: () => open(r.name) },
      })),
    empty: () => (here().elsewhere > 0 ? shell.t('shell.home.recipesElsewhere', { n: here().elsewhere }) : shell.t('shell.home.recipesEmpty')),
  };
}
