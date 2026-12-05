// `/<recipe>` in New task's box (owner 2026-12-04): the New recipe dialog names a recipe `/Release`, so typing it runs
// it. The / menu lists the recipes after the commands (the fields they ask for, their prompt's first line); sending
// `/Release 2.4.0 main` runs it (`automations.task.run`, the same command as `wisp run Release 2.4.0 main`, with the
// words filling its fields in order and the last field taking the rest) in New task's project when it has none of its
// own, and opens the task it started. A field left out opens the Run dialog with what was typed filled in, so nothing
// starts half-filled. In a task's reply box (owner 2026-12-05: the user makes their own /merge, /review…) the same
// `/name …` runs the recipe as a task under the open one (`recipeUnder`), in its folder; any other `/word` is still
// the task's own (its agent's commands), and wisp's reply commands (/btw, /goal…) are read first.
import { createSignal, untrack } from 'solid-js';
import { defineCommand, ownerOf, type Json, type PeerId, type PluginClient } from '@wisp/client';
import type { LaunchPick, PromptItem, PromptSourceDef } from '@wisp/shell';
import { t } from './i18n.ts';
import { fieldsOf } from './recipe.ts';

export interface SlashRecipe {
  readonly name: string;
  readonly title?: string;
  readonly prompt: string;
  readonly steps?: readonly string[];
  readonly project?: string;
}

// quiet: a peer without automations has no recipes, never an error toast
const tasks = defineCommand<{ peer: PeerId }, SlashRecipe[]>({ id: 'automations.tasks', owner: (a) => a.peer, wire: () => ({}), optimistic: 'none', pending: 'the recipes', quiet: true });
const start = defineCommand<{ peer: PeerId; name: string; words: string[]; project: string; parent?: string }, { id?: string } | null>({
  id: 'automations.task.run',
  owner: (a) => a.peer,
  wire: (a) => ({ name: a.name, words: a.words, ...runOver(a.project, a.parent) }),
  optimistic: 'none',
  pending: 'Run',
});

/**
 * What a run lays over the recipe (`RunTask.over`): the project it runs in, or, run from a task's reply box, that task
 * as its parent and no folder of its own (`project: null`), so it starts in the task's folder (its worktree) with the
 * task's agent unless the recipe names one, as a task started under another does (runtime's `side_of_main`).
 */
export function runOver(project: string, parent: string | undefined): { over?: Record<string, Json> } {
  if (parent) return { over: { parentId: parent, project: null } };
  return project ? { over: { project } } : {};
}

/** The recipes as last read: the menu reads them again when it opens (at most every few seconds), so a recipe made a
 *  moment ago is there the next time `/` is typed. */
const [known, setKnown] = createSignal<readonly SlashRecipe[]>([]);
// when they were last asked for (a signal, not a module `let`: tools/check's state rule)
const [readAt, setReadAt] = createSignal(0);
const READ_EVERY_MS = 3000;
function read(c: PluginClient, now = Date.now()): void {
  // untracked: the menu that asked doesn't run again because it asked
  if (now - untrack(readAt) < READ_EVERY_MS) return;
  setReadAt(now);
  c.run(tasks, { peer: c.home }).then(
    (rows) => setKnown(Array.isArray(rows) ? rows : []),
    () => undefined,
  );
}
/** After a recipe is saved or removed here: the next `/` reads them again. */
export const forgetRecipes = (): void => void setReadAt(0);

/** `a "two words" b` → `a`, `two words`, `b`. */
export function words(text: string): string[] {
  const out: string[] = [];
  for (const m of text.matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)) out.push(m[1] ?? m[2] ?? m[3] ?? '');
  return out;
}

/**
 * The recipe `/name …` runs and the values its words give its fields, in order (the last field takes the rest as
 * typed, so `/Fix the login page is blank` fills one `{issue}` with all of it); null when the text names no recipe.
 * The name is matched as written, else ignoring case. `missing`: fields no word reached.
 */
export function slashRecipe(text: string, recipes: readonly SlashRecipe[]): { recipe: SlashRecipe; values: Record<string, string>; words: string[]; missing: string[] } | null {
  const m = /^\/(\S+)(?:\s+([\s\S]*))?$/.exec(text.trim());
  if (!m?.[1]) return null;
  const name = m[1];
  const recipe = recipes.find((r) => r.name === name) ?? recipes.find((r) => r.name.toLowerCase() === name.toLowerCase());
  if (!recipe) return null;
  const fields = fieldsOf(recipe);
  const rest = (m[2] ?? '').trim();
  const values: Record<string, string> = {};
  const given: string[] = [];
  if (fields.length > 0 && rest) {
    const ws = words(rest);
    fields.forEach((f, i) => {
      const last = i === fields.length - 1;
      // the last field: the rest as typed (quotes kept off only when the rest is one quoted value)
      const v = last ? (ws.length - i === 1 ? (ws[i] ?? '') : restFrom(rest, i)) : (ws[i] ?? '');
      if (v) {
        values[f] = v;
        given.push(v);
      }
    });
  }
  return { recipe, values, words: given, missing: fields.filter((f) => !values[f]) };
}

/** `rest` from its `i`th word on, as typed. */
function restFrom(rest: string, i: number): string {
  let at = 0;
  const re = /"[^"]*"|'[^']*'|\S+/g;
  for (let n = 0; n < i; n += 1) {
    const m = re.exec(rest);
    if (!m) return '';
    at = m.index + m[0].length;
  }
  return rest.slice(at).trim();
}

const firstLine = (s: string): string => {
  const line = s.trim().split('\n')[0] ?? '';
  return line.length > 80 ? `${line.slice(0, 79)}…` : line;
};

/** The / menu's rows: recipes whose name has what's typed (its start first), while no word follows it. */
export function recipeItems(recipes: readonly SlashRecipe[], query: string): PromptItem[] {
  if (/\s/.test(query)) return [];
  const q = query.toLowerCase();
  const hit = recipes.filter((r) => r.name.toLowerCase().includes(q) || (r.title ?? '').toLowerCase().includes(q));
  const starts = (r: SlashRecipe): number => (r.name.toLowerCase().startsWith(q) ? 0 : 1);
  return [...hit]
    .sort((a, b) => starts(a) - starts(b) || a.name.localeCompare(b.name))
    .map((r) => {
      const fields = fieldsOf(r);
      return {
        value: `/${r.name}`,
        label: `/${r.name}`,
        // as the commands show theirs: what it takes after it, then what it does
        ...(fields.length > 0 && { detail: fields.map((f) => `{${f}}`).join(' ') }),
        hint: firstLine(r.prompt),
        icon: 'bolt',
        // a recipe that asks for fields leaves the caret after a space, for them
        insert: fields.length ? `/${r.name} ` : `/${r.name}`,
      };
    });
}

function send(text: string, ctx: { client: PluginClient; launch?: LaunchPick; say?: (text: string) => void }): boolean {
  const hit = slashRecipe(text, known());
  if (!hit) return false;
  const c = ctx.client;
  const name = hit.recipe.name;
  const project = hit.recipe.project ? '' : (ctx.launch?.cwd ?? '');
  if (hit.missing.length > 0) {
    c.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'automations.run' as never, params: { name, project, values: hit.values } as Json } });
    return true;
  }
  // the box empties now and says so; the task opens once it's made (ADR-0017: an answer within the frame)
  ctx.say?.(t('automations.slash.starting', { name }));
  c.run(start, { peer: c.home, name, words: hit.words, project }).then(
    (made) => {
      if (made?.id) c.navigate({ t: 'openTask', id: (made.id.includes(':') ? made.id : `${c.home}:${made.id}`) as never });
    },
    (e: unknown) => ctx.say?.(t('automations.slash.failed', { name, why: e instanceof Error ? e.message : String(e) })),
  );
  return true;
}

/**
 * `/name …` sent from a task's reply box: the recipe runs as a task under that one (`parentId`) and its page opens. Only
 * a task on this wisp (the recipes are this wisp's); a reply with a time picked (Send later) is left to Send later. A
 * field left out opens the Run dialog for this task, filled in with what was typed. Refused: the text comes back.
 */
export function recipeUnder(text: string, ctx: { client: PluginClient; task: string; launch?: LaunchPick; restore?: (text: string) => void }): boolean {
  if (ctx.launch?.at !== undefined) return false;
  const hit = slashRecipe(text, known());
  const c = ctx.client;
  const peer = ctx.task.includes(':') ? ownerOf(ctx.task) : c.home;
  if (!hit || peer !== c.home) return false;
  const name = hit.recipe.name;
  const parent = ctx.task.slice(ctx.task.indexOf(':') + 1);
  if (hit.missing.length > 0) {
    c.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'automations.run' as never, params: { name, project: '', parent, values: hit.values } as Json } });
    return true;
  }
  c.run(start, { peer, name, words: hit.words, project: '', parent }).then(
    (made) => {
      if (made?.id) c.navigate({ t: 'openTask', id: (made.id.includes(':') ? made.id : `${peer}:${made.id}`) as never });
    },
    () => ctx.restore?.(text),
  );
  return true;
}

export const recipeSource: PromptSourceDef = {
  id: 'automations.slash',
  trigger: '/',
  where: ['home'],
  // after New task's own commands
  order: 90,
  items: (query, ctx) => {
    read(ctx.client);
    return recipeItems(known(), query);
  },
  send,
};

/** The same recipes in a task's reply box, after wisp's own reply commands; sent, one runs under the task. */
export const replyRecipeSource: PromptSourceDef = {
  id: 'automations.slash.reply',
  trigger: '/',
  where: ['reply'],
  order: 90,
  items: (query, ctx) => {
    // a task on another computer: its recipes aren't this wisp's
    if (ctx.peer && ctx.peer !== ctx.client.home) return [];
    read(ctx.client);
    return recipeItems(known(), query);
  },
  send: recipeUnder,
};
