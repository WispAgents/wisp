// `/<recipe>` in New task's box (owner 2026-12-04): the New recipe dialog names a recipe `/Release`, so typing it runs
// it. The / menu lists the recipes after the commands (the fields they ask for, their prompt's first line); sending
// `/Release 2.4.0 main` runs it (`automations.task.run`, the same command as `wisp run Release 2.4.0 main`, with the
// words filling its fields in order and the last field taking the rest) in New task's project when it has none of its
// own, and opens the task it started. A field left out opens the Run dialog with what was typed filled in, so nothing
// starts half-filled. Only New task's box: a reply's `/word` is the task's own (its agent's commands, /goal, /btw).
import { createSignal, untrack } from 'solid-js';
import { defineCommand, type Json, type PeerId, type PluginClient } from '@wisp/client';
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
const start = defineCommand<{ peer: PeerId; name: string; words: string[]; project: string }, { id?: string } | null>({
  id: 'automations.task.run',
  owner: (a) => a.peer,
  wire: (a) => ({ name: a.name, words: a.words, ...(a.project && { over: { project: a.project } }) }),
  optimistic: 'none',
  pending: 'Run',
});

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
