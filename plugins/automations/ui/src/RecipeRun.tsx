// A recipe from the launcher (v1 automations.js runRecipe, F-comp-37): a dialog with its prompt, a field for each
// `{field}` it asks for, the project when it isn't tied to one (the launcher's pick first), and Run. Always waits for
// Run, even with nothing to fill in, so a click on a recipe never launches it outright. Run starts it
// (`automations.task.run`) and the dialog closes; a refusal keeps it open with why. Opened from a task's reply box
// (`parent`): it runs under that task, in its folder (no project to pick), and the task it made opens.
import { createMemo, createResource, createSignal, For, Show, type JSX } from 'solid-js';
import { defineCommand, homeSetting, type PeerId, type PluginClient } from '@wisp/client';
import { PROJECT_ORDER, projectList, useRunWords, useShell } from '@wisp/shell';
import { Button, Dialog, Field, Inline, Input, Select, Stack, Text, useSignal } from '@wisp/ui';
import { t } from './i18n.ts';
import { fieldsOf, runProject } from './recipe.ts';
import { runOver } from './slash.ts';
import './i18n/lazy.ts';

export const RUN_VIEW = 'automations.run';

interface Declared {
  readonly name: string;
  /** its name as written, when the name (a key) can't hold it */
  readonly title?: string;
  readonly prompt: string;
  readonly steps?: readonly string[];
  readonly project?: string;
  readonly agent?: string;
  readonly model?: string;
  readonly mode?: string;
}

const tasks = defineCommand<{ peer: PeerId }, Declared[]>({ id: 'automations.tasks', owner: (a) => a.peer, wire: () => ({}), optimistic: 'none', pending: 'the recipe' });
const start = defineCommand<{ peer: PeerId; name: string; params: Record<string, string>; project: string; parent?: string }, { id?: string } | null>({
  id: 'automations.task.run',
  owner: (a) => a.peer,
  wire: (a) => ({ name: a.name, params: a.params, ...runOver(a.project, a.parent) }),
  optimistic: 'none',
  pending: 'Run',
});

export default function RecipeRun(props: { readonly client: PluginClient; readonly params: { name: string; project: string; parent?: string; values?: Record<string, string> } }): JSX.Element {
  // the run in the picker's words, never its ids (QA r15 #3)
  const shell = useShell();
  const runWords = useRunWords(shell);
  const c = props.client;
  const say = t as (k: string, v?: Readonly<Record<string, string | number>>) => string;
  const [list] = createResource(() => c.run(tasks, { peer: c.home }).catch(() => [] as Declared[]));
  const recipe = createMemo(() => list()?.find((r) => r.name === props.params.name));
  const label = (): string => recipe()?.title?.trim() || props.params.name;
  const fields = createMemo(() => (recipe() ? fieldsOf(recipe() as Declared) : []));
  const [values, setValues] = createSignal<Record<string, string>>({ ...props.params.values });
  // the caret in the first field still empty (`/name …` may have filled the ones before it)
  const firstEmpty = createMemo(() => fields().find((f) => !(props.params.values?.[f] ?? '').trim()));
  const rows = useSignal(c.entities.list<unknown>('project'));
  const order = useSignal(homeSetting(c, PROJECT_ORDER)); // this wisp's order, not another computer's (doc25c)
  // in the launcher's order (Settings › Projects), as Home lists them
  const projects = createMemo(() => projectList(rows(), order()));
  const pick = useSignal(shell.projectFilter?.value ?? (() => 'all'));
  // the launcher's project until one is picked here ('' is No folder, picked)
  const [chosen, setProject] = createSignal<string | undefined>(props.params.project || undefined);
  const project = (): string => chosen() ?? runProject('', pick(), projects());
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal('');
  const close = (): void => c.navigate({ t: 'closeOverlay', id: RUN_VIEW as never });
  const missing = (): boolean => fields().some((f) => !(values()[f] ?? '').trim());
  const run = (): void => {
    if (busy() || missing()) return;
    setBusy(true);
    setError('');
    const parent = props.params.parent;
    const where = parent || recipe()?.project ? '' : project();
    c.run(start, { peer: c.home, name: props.params.name, params: values(), project: where, ...(parent && { parent }) }).then((made) => {
      close();
      if (parent && made?.id) c.navigate({ t: 'openTask', id: (made.id.includes(':') ? made.id : `${c.home}:${made.id}`) as never });
    }, (e: unknown) => {
      setBusy(false);
      setError(e instanceof Error ? e.message : String(e));
    });
  };
  return (
    <Dialog
      part="automations.run"
      title={label()}
      open
      onOpenChange={(o) => !o && close()}
      footer={
        <Inline gap="2" justify="between">
          <Text size="xs" tone="muted">
            {((r) => (r?.agent ? runWords({ agent: r.agent, model: r.model, cwd: r.project || project() || undefined }) : say('automations.run.launcher')))(recipe())}
          </Text>
          <Button variant="primary" size="sm" icon="enter" loading={busy()} disabled={missing() || !recipe()} onClick={run}>
            {say('automations.run.run')}
          </Button>
        </Inline>
      }
    >
      <Stack gap="4">
        <Text size="sm" tone="muted" part="automations.run.prompt">
          {recipe()?.prompt ?? ''}
        </Text>
        <For each={fields()}>
          {(f, i) => (
            <Field label={f}>
              <Input value={values()[f] ?? ''} onInput={(v) => setValues({ ...values(), [f]: v })} spellcheck={false} autofocus={firstEmpty() === undefined ? i() === 0 : f === firstEmpty()} onKeyDown={(e) => e.key === 'Enter' && !e.isComposing && run()} />
            </Field>
          )}
        </For>
        <Show when={recipe() && !recipe()?.project && !props.params.parent}>
          <Field label={say('automations.recipe.project')}>
            <Select
              aria-label={say('automations.recipe.project')}
              value={project()}
              onChange={setProject}
              items={[{ value: '', label: say('automations.run.noFolder') }, ...projects().map((p) => ({ value: p.path, label: p.name }))]}
            />
          </Field>
        </Show>
        <Show when={error()}>
          <Text size="sm" tone="bad">
            {say('automations.run.failed', { name: label(), why: error() })}
          </Text>
        </Show>
      </Stack>
    </Dialog>
  );
}
