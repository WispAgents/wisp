// Rerun… (v1 actions.js rerunDialog, F-task-43/44): the task's prompt to edit, where it runs (another computer, when
// there are others), its mode and harness, then Rerun: a new task from this one's spec (`rerun.ts`); the old one stays.
import { Show, createResource, createSignal, type JSX } from 'solid-js';
import { entityKey, newRowId, ownerOf, type EntityKey, type PeerId } from '@wisp/client';
import { AutoRunner, Button, Select, Stack, Text, TextArea, useSignal, Wrap } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { SESSION, type SessionRow } from '../rows.ts';
import { create, specOf } from './commands.ts';
import { harnessOf } from './harness.ts';
import { RunnerPicker } from './RunnerPicker.tsx';
import { rerunArgs, rerunPlace, startEdits, type RerunEdits } from './rerun.ts';
import { placeOn } from './run-on.ts';
import '../i18n/lazy.ts';
import '../i18n/home.ts';

export default function Rerun(props: { readonly params: { readonly id: string; readonly agent?: string } }): JSX.Element {
  const shell = useShell();
  const t = shell.t;
  const key = props.params.id as EntityKey;
  const peer = ownerOf(key);
  const row = useSignal(shell.client.entities.row<SessionRow>(SESSION, key));
  const harnesses = useSignal(shell.harnesses());
  const peers = useSignal(shell.client.peers.list());
  const [spec] = createResource(() => shell.client.commands.run(specOf, { id: key }));
  const [edits, setEdits] = createSignal<RerunEdits | undefined>();
  // what it ran on: the row's harness and its summary's model and thinking
  const ran = (): { agent: string; model?: string; effort?: string } | undefined => {
    const r = row();
    const sum = (r?.summary ?? {}) as { model?: string; effort?: string };
    return r ? { agent: r.agent, ...(sum.model && { model: sum.model }), ...(sum.effort && { effort: sum.effort }) } : undefined;
  };
  const e = (): RerunEdits | undefined => edits() ?? (spec() ? startEdits(spec() as never, peer, props.params.agent, ran()) : undefined);
  const set = (p: Partial<RerunEdits>): void => {
    const cur = e();
    if (cur) setEdits({ ...cur, ...p });
  };
  const [picking, setPicking] = createSignal(false);
  // finding or cloning the repo on another computer takes a while: Run shows it's working and takes no second press,
  // which started a second copy of the task (feedback audit 2026-12-04)
  const [placing, setPlacing] = createSignal(false);
  const go = (): void => {
    const s = spec();
    const x = e();
    if (!s || !x?.prompt.trim() || placing()) return;
    const id = entityKey(x.peer as PeerId, newRowId());
    const begin = (cwd: string | undefined): void => {
      void shell.client.commands.run(create, rerunArgs({ ...(s as never as object), ...(cwd !== undefined && { cwd }) } as never, x, { of: key, id, at: Date.now() }) as never).catch(() => undefined);
      shell.navigate({ t: 'closeOverlay', id: 'shell.rerun' as never });
      shell.navigate({ t: 'openTask', id: id as never });
    };
    const cwd = (s as { cwd?: string }).cwd ?? '';
    if (x.peer === peer || !cwd) return begin(undefined);
    // on another computer: its checkout of the repo (v1 places.js), as New task's Run on does
    const where = shell.client.peers.name(x.peer as PeerId);
    const name = cwd.split(/[\\/]/).filter(Boolean).pop() ?? cwd;
    shell.toast.show(t('shell.runOn.setting', { name, where }));
    setPlacing(true);
    placeOn({ cwd, peer: x.peer, home: peer, name, where, run: (cmd, args) => shell.client.commands.run(cmd, args), say: (n, w) => t('shell.runOn.noOrigin', { name: n, where: w }) })
      .then(begin, (err: unknown) => shell.toast.error(err instanceof Error ? err.message : t('shell.runOn.failed', { where })))
      .finally(() => setPlacing(false));
  };
  return (
    <Show when={e()} fallback={<Text tone="muted">{t('shell.rerun.loading')}</Text>}>
      {(x) => (
        <Stack gap="4" part="rerun.body">
          <TextArea value={x().prompt} onInput={(v) => set({ prompt: v })} minRows={3} maxRows={12} spellcheck={false} aria-label={t('shell.rerun.prompt')} />
          {/* a Wrap group (design/layout.md): on a phone the bar doesn't fit one line, and an Inline shrank the mode's
              select to its frame with no value showing (QA r14 phone #6); what doesn't fit goes to the next line whole */}
          <Wrap gap="2" align="center" part="rerun.bar">
            <Show when={peers().length > 1}>
              <Select
                aria-label={t('shell.rerun.where')}
                value={x().peer}
                onChange={(v) => set({ peer: v })}
                items={peers().map((p) => ({ value: p, label: p === peer ? t('shell.rerun.here', { name: shell.client.peers.name(p) }) : shell.client.peers.name(p) }))}
              />
            </Show>
            <Select aria-label={t('shell.rerun.mode')} value={x().mode} onChange={(v) => set({ mode: v })} items={['plan', 'edits', 'auto'].map((m) => ({ value: m, label: t(`shell.mode.${m}`) }))} />
            <AutoRunner
              harness={x().agent ? harnessOf(harnesses(), x().agent).name : t('shell.rerun.auto')}
              model={x().model || undefined}
              logo={harnessOf(harnesses(), x().agent).logo}
              title={t('shell.rerun.runner')}
              onClick={() => setPicking(!picking())}
            />
            <span data-kit="grow" />
            <Button variant="primary" size="sm" icon="rerun" disabled={!x().prompt.trim()} loading={placing()} onClick={go} part="rerun.go">
              {t('shell.rerun.go')}
            </Button>
          </Wrap>
          <Text size="sm" tone="muted">
            {((p) => t(p.key, { ...p.vars, where: shell.client.peers.name(x().peer as PeerId), title: row()?.title ?? '' }))(rerunPlace((spec() ?? { prompt: '' }) as never))}
          </Text>
          <RunnerPicker
            open={picking()}
            onOpenChange={setPicking}
            anchor={() => [...document.querySelectorAll('[data-kit="au-runner-btn"]')].at(-1)}
            peer={x().peer}
            value={{ agent: x().agent, model: x().model, effort: x().effort }}
            onChange={(r) => set({ agent: r.agent, model: r.model, effort: r.effort })}
          />
        </Stack>
      )}
    </Show>
  );
}
