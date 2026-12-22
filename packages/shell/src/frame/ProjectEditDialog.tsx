// Edit project (v1 projects.js editProject, #663): a project's right-click menu opens it. Its name and colour; Save
// closes at once and the change shows everywhere the project does, put back with a toast if refused. A new name
// renames the project (as the Projects sheet does) and the list's pick follows it.
import { createSignal, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { ProjectEdit, useSignal } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { projectList } from './rows-view.ts';
import { PROJECT_COLORS, keepPlace, putProject, renameProject, specOf } from './project-commands.ts';
import { PROJECT_EDIT, editPlan, pickAfter } from './project-menu.ts';
import '../i18n/lazy.ts';

const tilde = (path: string): string => path.replace(/^\/(?:Users|home)\/[^/]+/, '~').replace(/^[A-Za-z]:\\Users\\[^\\]+/, '~');

export default function ProjectEditDialog(props: { readonly client: PluginClient; readonly params: { readonly id: string; readonly peer: string } }): JSX.Element {
  const shell = useShell();
  const t = shell.t;
  const peer = props.params.peer;
  const rows = useSignal(shell.client.entities.list<unknown>('project'));
  const was = projectList(rows(), undefined).find((p) => p.id === props.params.id);
  const [name, setName] = createSignal(was?.name ?? props.params.id);
  const [color, setColor] = createSignal(was?.color || 'slate');
  const close = (): void => shell.navigate({ t: 'closeOverlay', id: PROJECT_EDIT as never });
  const save = (): void => {
    if (!was) return close();
    const plan = editPlan({ ...was, color: was.color || 'slate' }, name(), color(), projectList(rows(), undefined).map((p) => p.id));
    close();
    const spec = { ...specOf(rows(), was.id), ...(plan.color !== undefined && { color: plan.color }) };
    const recolour = (at: string): Promise<unknown> => (plan.color === undefined ? Promise.resolve() : shell.client.commands.run(putProject, { peer, name: at, spec }));
    if (plan.to === undefined) return void recolour(was.id).catch(() => undefined);
    const to = plan.to;
    const filter = shell.projectFilter;
    if (filter) filter.set(pickAfter(filter.value(), was.id, to));
    void shell.client.commands
      .run(renameProject, { peer, from: was.id, to, spec })
      .then(() => keepPlace(shell, peer, was.id, to))
      .then(() => recolour(to))
      .catch(() => {
        if (filter) filter.set(pickAfter(filter.value(), to, was.id));
      });
  };
  return (
    <ProjectEdit
      name={name()}
      onName={setName}
      color={color()}
      colours={PROJECT_COLORS.map((c) => ({ value: c, label: t(`shell.projects.color.${c}`) }))}
      onColour={setColor}
      where={tilde(was?.path ?? '')}
      nameLabel={t('shell.projects.edit.name')}
      colourLabel={t('shell.projects.edit.colour')}
      cancelLabel={t('shell.stop.cancel')}
      saveLabel={t('shell.phone.save')}
      onCancel={close}
      onSave={save}
    />
  );
}
