// A recipe (v1 automations.js recipeForm, opened by Save as recipe… in a task's menu, + New in New task's recipes and
// Edit in Automations), edited as New task's own box (owner 2026-12-04, design/mockups/recipe-new.html option B): its
// name as `/Name` (how it's run from the box), then the prompt in a PromptCard with "in [project]" over it and the mode
// and the harness under it (`{version}` is marked as a field, asked when it's run). Create recipe (or ⌘↵) saves it
// (`automations.task.set`) and opens Settings → Automations on it; Cancel keeps nothing.
import { createMemo, createSignal, For, Show, type JSX } from 'solid-js';
import { defineCommand, type PeerId, type PluginClient } from '@wisp/client';
import { projectList, RunnerPicker, useRunWords, useShell } from '@wisp/shell';
import { AutoRunner, Button, Dialog, Inline, Input, Kbd, Pill, PromptCard, Select, Stack, Text, useSignal } from '@wisp/ui';
import { t } from './i18n.ts';
import { recipeBody, recipeKey, recipeName, recipeParams, type RecipeDraft } from './recipe.ts';
import { forgetRecipes } from './slash.ts';
import './i18n/lazy.ts';

const save = defineCommand<{ peer: PeerId; draft: RecipeDraft; base?: Readonly<Record<string, unknown>> | undefined }, unknown>({
  id: 'automations.task.set',
  owner: (a) => a.peer,
  wire: (a) => recipeBody(a.draft, a.base),
  optimistic: 'none',
  pending: 'Create recipe',
});
/** Edit that renamed it: the old name goes once the new one is saved (v1 PATCHed one row; v2 keys a task by name) */
const removeOld = defineCommand<{ peer: PeerId; name: string }, unknown>({ id: 'automations.task.remove', owner: (a) => a.peer, wire: (a) => ({ name: a.name }), optimistic: 'none', pending: 'Save' });
/** the recipe as saved, for an edit: what the editor doesn't show is kept */
const saved = defineCommand<{ peer: PeerId }, readonly Record<string, unknown>[]>({ id: 'automations.tasks', owner: (a) => a.peer, wire: () => ({}), optimistic: 'none', pending: 'Save' });

/** the task's first turn (v1 saveAsRecipe: `s.turns[0].prompt`) */
const firstTurn = defineCommand<{ key: string; id: string }, readonly { prompt?: string }[]>({
  id: 'runtime.turns',
  owner: (a) => a.key,
  wire: (a) => ({ id: a.id, before: 1, limit: 1 }),
  optimistic: 'none',
  pending: 'the task’s first prompt',
});

export const RECIPE_VIEW = 'automations.recipe';

export default function RecipeEditor(props: { readonly client: PluginClient; readonly params: RecipeDraft }): JSX.Element {
  const c = props.client;
  const say = t as (k: string, v?: Readonly<Record<string, string | number>>) => string;
  const shell = useShell();
  const harnesses = useSignal(shell.harnesses());
  // the run in the picker's words (QA r15 #3: it printed "claude · opus · high"): the chip shows the harness apart
  const runWords = useRunWords(shell);
  const harnessName = (): string => (runner().agent ? (harnesses().find((h) => h.id === runner().agent)?.name ?? runner().agent) : say('automations.form.launcherDefault'));
  const modelWords = (): string | undefined => {
    if (!runner().agent) return undefined;
    const all = runWords({ ...runner(), cwd: project() || undefined });
    return all.startsWith(`${harnessName()} · `) ? all.slice(harnessName().length + 3) : all;
  };
  const [name, setName] = createSignal(props.params.name);
  const editing = props.params.editing;
  const key = (): string => recipeKey(name(), props.params.name, editing);
  const [prompt, setPrompt] = createSignal(props.params.prompt);
  const from = props.params.session;
  if (from && !props.params.prompt)
    void c
      .run(firstTurn, { key: from, id: from.slice(from.indexOf(':') + 1) })
      .then((turns) => !prompt() && setPrompt(turns[0]?.prompt ?? ''))
      .catch(() => undefined);
  const [project, setProject] = createSignal(props.params.project ?? '');
  const [mode, setMode] = createSignal(props.params.mode ?? '');
  // the harness, model and effort it runs on ('' : the launcher's), picked in New task's runner picker
  const [runner, setRunner] = createSignal({ agent: props.params.agent ?? '', model: props.params.model ?? '', effort: props.params.effort ?? '' });
  const [picking, setPicking] = createSignal(false);
  let runnerBtn: HTMLButtonElement | undefined;
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal('');
  const rows = useSignal(c.entities.list<unknown>('project'));
  const projects = createMemo(() => projectList(rows(), undefined));
  const params = createMemo(() => recipeParams(prompt()));
  const close = (): void => c.navigate({ t: 'closeOverlay', id: RECIPE_VIEW as never });
  const create = (): void => {
    if (!recipeName(name()) || !prompt().trim()) {
      setError(say('automations.recipe.need'));
      return;
    }
    setBusy(true);
    setError('');
    const as = key();
    const draft = { ...props.params, ...runner(), name: name(), key: as, prompt: prompt(), project: project(), mode: mode() };
    (editing ? c.run(saved, { peer: c.home }).then((all) => all.find((r) => r['name'] === editing)) : Promise.resolve(undefined))
      .then((base) => c.run(save, { peer: c.home, draft, base }))
      .then(() => (editing && editing !== as ? c.run(removeOld, { peer: c.home, name: editing }) : undefined))
      .then(
        () => {
          forgetRecipes();
          close();
          // Edit came from the Automations list, which reads its lists again; Save as recipe… opens it on the recipe
          if (editing) return;
          c.navigate({ t: 'openOverlay', overlay: { kind: 'viewer', id: 'shell-settings.sheet' as never, params: { pane: 'automations' } } });
        },
        (e: unknown) => {
          setBusy(false);
          setError(e instanceof Error ? e.message : String(e));
        },
      );
  };
  return (
    <Dialog
      part="automations.recipe"
      title={say(editing ? 'automations.recipe.edit' : 'automations.recipe.title')}
      open
      onOpenChange={(o) => !o && close()}
      closeOnOutside={false}
      footer={
        <Inline gap="2" justify="between" align="center">
          <Show when={key()} fallback={<span />}>
            <Text size="sm" tone="faint" truncate title={say('automations.recipe.runFrom', { name: key() })}>
              {say('automations.recipe.runFrom', { name: key() })}
            </Text>
          </Show>
          <Inline gap="2" align="center">
            <Button variant="ghost" size="sm" onClick={close}>
              {say('automations.recipe.cancel')}
            </Button>
            <Button variant="primary" size="sm" loading={busy()} onClick={create}>
              {say(editing ? 'automations.recipe.save' : 'automations.recipe.create')}
              <Kbd keys={['⌘', '↵']} inline />
            </Button>
          </Inline>
        </Inline>
      }
    >
      <Stack gap="3">
        <Stack gap="1">
          <Input
            variant="title"
            prefix="/"
            value={name()}
            onInput={setName}
            maxLength={60}
            spellcheck={false}
            placeholder={say('automations.recipe.namePlaceholder')}
            aria-label={say('automations.recipe.name')}
            autofocus
          />
          <Show when={key() && key() !== name().trim()}>
            <Text size="sm" tone="muted">
              {say('automations.recipe.savedAs', { name: key() })}
            </Text>
          </Show>
        </Stack>
        <PromptCard
          part="automations.recipe.prompt"
          aria-label={say('automations.recipe.prompt')}
          value={prompt()}
          onInput={setPrompt}
          placeholder={say('automations.recipe.promptPlaceholder')}
          fields
          minRows={4}
          maxRows={12}
          onSubmit={create}
          top={
            <>
              <Text size="sm" tone="faint" nowrap>
                {say('automations.recipe.in')}
              </Text>
              <Select
                variant="chip"
                aria-label={say('automations.recipe.project')}
                value={project()}
                onChange={setProject}
                items={[{ value: '', label: say('automations.recipe.anyProjectShort') }, ...projects().map((p) => ({ value: p.path, label: p.name }))]}
              />
            </>
          }
          bar={
            <>
              <Select
                variant="chip"
                icon="spark"
                aria-label={say('automations.recipe.mode')}
                value={mode()}
                onChange={setMode}
                items={['', 'plan', 'edits', 'auto'].map((m) => ({ value: m, label: say(`automations.recipe.mode.${m || 'default'}`) }))}
              />
              <AutoRunner
                part="automations.recipe.runner"
                ref={(el) => (runnerBtn = el)}
                harness={harnessName()}
                model={modelWords()}
                logo={harnesses().find((h) => h.id === runner().agent)?.logo}
                title={say('automations.recipe.harnessTitle')}
                onClick={() => setPicking(!picking())}
              />
              <RunnerPicker
                open={picking()}
                onOpenChange={setPicking}
                anchor={() => runnerBtn}
                peer={c.home}
                value={runner()}
                onChange={(r) => setRunner({ agent: r.agent, model: r.model ?? '', effort: r.effort ?? '' })}
              />
            </>
          }
        />
        <Inline gap="2" align="center">
          <Show when={params().length} fallback={<Text size="sm" tone="faint">{say('automations.recipe.noFields')}</Text>}>
            <Text size="sm" tone="faint" nowrap>
              {say('automations.recipe.asks')}
            </Text>
            <For each={params()}>
              {(p) => (
                <Pill variant="outline" size="sm" part="automations.recipe.field">
                  {p}
                </Pill>
              )}
            </For>
          </Show>
        </Inline>
        <Show when={error()}>
          <Text size="sm" tone="bad">
            {error()}
          </Text>
        </Show>
      </Stack>
    </Dialog>
  );
}
