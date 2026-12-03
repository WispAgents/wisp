// Remove project, asked first (v1 projects.js, #663; audit C2): what happens to its tasks and files, then the red
// button. Its chip goes at once, the list's pick lets go of it (All when it was the only one), New task starts in
// another project; a refusal puts it all back with a toast. Nothing on disk is touched.
import { createMemo, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { Button, Inline, Stack, Text, useSignal } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { SESSION, type SessionRow } from '../rows.ts';
import { projectCounts, projectList } from './rows-view.ts';
import { dropProject } from './project-commands.ts';
import { projectRemoveAsk } from './project-remove.ts';
import { PROJECT_REMOVE, pickAfter } from './project-menu.ts';
import '../i18n/lazy.ts';

export default function ProjectRemoveDialog(props: { readonly client: PluginClient; readonly params: { readonly id: string; readonly peer: string } }): JSX.Element {
  const shell = useShell();
  const t = shell.t;
  const id = props.params.id;
  const rows = useSignal(shell.client.entities.list<unknown>('project'));
  const sessions = useSignal(shell.client.entities.list<SessionRow>(SESSION));
  const ask = createMemo(() => {
    const list = projectList(rows(), undefined);
    const p = list.find((x) => x.id === id);
    return projectRemoveAsk(p?.name ?? id, projectCounts(sessions(), list).get(id) ?? 0, t);
  });
  const close = (): void => shell.navigate({ t: 'closeOverlay', id: PROJECT_REMOVE as never });
  const confirm = (): void => {
    close();
    const filter = shell.projectFilter;
    const before = filter?.value();
    if (filter && before !== undefined) filter.set(pickAfter(before, id));
    void shell.client.commands.run(dropProject, { peer: props.params.peer, name: id }).catch(() => {
      if (filter && before !== undefined) filter.set(before);
    });
  };
  return (
    <Stack gap="4" part="project.remove">
      <Text tone="muted">{ask().body}</Text>
      <Inline gap="3" justify="end">
        <Button variant="ghost" onClick={close} part="project.remove.cancel">
          {t('shell.stop.cancel')}
        </Button>
        <Button variant="danger" onClick={confirm} part="project.remove.ok">
          {ask().ok}
        </Button>
      </Inline>
    </Stack>
  );
}
