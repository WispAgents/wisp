// @vitest-environment happy-dom
// design/worktrees-on-done.md § Sandboxes: Mark done asks about the task's sandbox in the same dialog as its folders.
// Remove sends the folders to worktrees.done.apply (on the task's wisp) and the sandboxes to sandbox.drop (on this
// client's own); a task running in a sandbox answers by this client's own setting, and Always do this writes it there.
import { afterEach, expect, test } from 'vitest';
import { render } from 'solid-js/web';
import { signal } from '@wisp/client';
import { ShellProvider } from '@wisp/shell';
import { KitProvider } from '@wisp/ui';
import DoneDialog from '../src/panes/DoneDialog.tsx';
import type { DoneFolder } from '../src/types.ts';
import { until } from './until.ts';

afterEach(() => {
  document.body.innerHTML = '';
});

const folder: DoneFolder = { path: '/w/a', task: 's1', title: 'Fix', own: true, branch: 'wisp/a', size: null, only: 0, uncommitted: 0, unpushed: 0, pr: null, kept: false };

function open(key: string, answers: { folders: DoneFolder[]; sandboxes: unknown[] }) {
  const calls: { id: string; args: Record<string, unknown> }[] = [];
  const toasts: string[] = [];
  const client = {
    home: 'laptop',
    entities: { row: () => signal(undefined) },
    run: async (cmd: { id: string }, args: Record<string, unknown>) => {
      calls.push({ id: cmd.id, args });
      if (cmd.id === 'worktrees.done.list') return { folders: answers.folders, onDone: 'ask' };
      if (cmd.id === 'sandbox.ofTask') return { sandboxes: answers.sandboxes };
      if (cmd.id === 'sandbox.drop') return { dropped: 1 };
      if (cmd.id === 'worktrees.done.apply') return { removed: args['remove'] ?? [], kept: [], failed: [] };
      return {};
    },
    navigate: () => undefined,
  };
  const shell = { toast: { success: (s: string) => void toasts.push(s), error: (s: string) => void toasts.push(s) } };
  const host = document.createElement('div');
  document.body.append(host);
  const stop = render(
    () => (
      <KitProvider t={(k) => k}>
        <ShellProvider value={shell as never}>
          <DoneDialog client={client as never} params={{ key, only: false, n: 2, sb: 1 }} />
        </ShellProvider>
      </KitProvider>
    ),
    host,
  );
  return { host, calls, toasts, stop };
}

const click = (el: Element | null): void => void (el as HTMLElement | null)?.click();

test('remove_sends_the_folder_to_worktrees_and_the_sandbox_to_sandbox_drop', async () => {
  const d = open('laptop:s1', { folders: [folder], sandboxes: [{ machine: 'm1', sandbox: 'sb1', name: 'Sandbox app', owner: 'task', state: 'online', holds: false }] });
  await until(() => d.host.querySelectorAll('[data-part="worktrees.folders.item"]').length === 2);
  expect(d.host.textContent).toContain('Its sandbox');
  expect(d.host.textContent).toContain('Sandbox app');
  // both clean, both ticked: Remove 2
  click(d.host.querySelector('[data-part="worktrees.folders.remove"]'));
  await until(() => d.toasts.length === 2);
  const of = (id: string) => d.calls.filter((c) => c.id === id).map((c) => c.args);
  expect(of('sandbox.ofTask')).toEqual([{ peer: 'laptop', task: 'laptop:s1' }]);
  expect(of('worktrees.done.apply')).toEqual([{ peer: 'laptop', sessionId: 's1', remove: ['/w/a'], force: [] }]);
  expect(of('sandbox.drop')).toEqual([{ peer: 'laptop', machine: 'm1' }]);
  expect(d.toasts).toContain('Deleted its sandbox');
  d.stop();
});

test('a_task_in_a_sandbox_keeps_a_sandbox_holding_work_unless_ticked_and_always_writes_this_computers_setting', async () => {
  const d = open('sbx:s1', {
    folders: [],
    sandboxes: [{ machine: 'm1', sandbox: 'sb1', name: 'Sandbox app', owner: 'task', state: 'online', holds: true, uncommitted: 0 }],
  });
  await until(() => d.host.querySelectorAll('[data-part="worktrees.folders.item"]').length === 1);
  expect(d.host.textContent).toContain('Changes not pushed');
  const remove = d.host.querySelector('[data-part="worktrees.folders.remove"]') as HTMLButtonElement;
  expect(remove.disabled, 'holding work: unticked, so Remove has nothing').toBe(true);
  click(d.host.querySelector('[data-part="worktrees.folders.tick"] input') ?? d.host.querySelector('[data-part="worktrees.folders.tick"]'));
  click(d.host.querySelector('[data-part="worktrees.folders.always"] input') ?? d.host.querySelector('[data-part="worktrees.folders.always"]'));
  await until(() => !remove.disabled);
  click(remove);
  await until(() => d.calls.some((c) => c.id === 'sandbox.drop'));
  const of = (id: string) => d.calls.filter((c) => c.id === id).map((c) => c.args);
  expect(of('sandbox.drop')).toEqual([{ peer: 'laptop', machine: 'm1' }]);
  expect(of('worktrees.done.apply'), 'no folder to remove on the sandbox’s wisp').toEqual([]);
  expect(of('settings.set')).toEqual([{ peer: 'laptop', key: 'worktrees.onDone', value: 'remove' }]);
  d.stop();
});
