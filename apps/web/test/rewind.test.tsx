// @vitest-environment happy-dom
// Edit from here (ADR-0256): off, a message's tools don't have it; on, it asks first, files kept unless picked, what
// they'd lose named before the button turns red; then the message is in the box and can be brought back.
import { afterEach, expect, test } from 'vitest';
import { createClient, peerId, type EntityKey } from '@wisp/client';
import { createShell, nullPlatform, type ShellWindow } from '@wisp/shell';
import { createToaster } from '@wisp/ui';
import { createMockPeer } from '../dev/mock-peer.ts';
import { memTransport } from '../dev/mem-transport.ts';
import { pluginUis } from '../src/plugins.ts';
import { until } from './until.ts';

let stops: (() => void)[] = [];
afterEach(() => {
  for (const s of stops) s();
  stops = [];
  document.body.innerHTML = '';
});

const part = <T extends HTMLElement = HTMLElement>(name: string): T | null => document.querySelector<T>(`[data-part~="${name}"]`);

async function openTask(on: boolean) {
  const home = peerId('local');
  const client = createClient({ clientId: 'c1', build: 't', home, width: 1440 });
  const shell = createShell({ client, toaster: createToaster(), platform: nullPlatform({ kind: 'browser' }), home, window: window as unknown as ShellWindow });
  for (const { def } of pluginUis()) if (def) shell.register(def);
  const sent: { id: string; args: Record<string, unknown> }[] = [];
  const run = client.commands.run.bind(client.commands);
  client.commands.run = ((cmd: { id: string }, args: Record<string, unknown>) => (sent.push({ id: cmd.id, args }), run(cmd as never, args as never))) as typeof client.commands.run;
  await client.start([{ peer: home, name: 'mock', transport: memTransport(createMockPeer({ epoch: 'e1' })) }]);
  const root = document.createElement('div');
  document.body.append(root);
  const stop = shell.render(root);
  stops.push(() => {
    stop();
    shell.dispose();
  });
  const rows = client.entities.list<{ id: string; title: string }>('session');
  await until(() => rows().some((r) => r.title.startsWith('Add rate limiting')));
  const task = rows().find((r) => r.title.startsWith('Add rate limiting')) as { id: string };
  if (on) await run({ id: 'settings.set', owner: () => home, optimistic: 'none', pending: '' } as never, { key: 'runtime.rewind', value: true } as never);
  client.nav.navigate({ t: 'openTask', id: task.id as EntityKey as never });
  await until(() => part('turn.fork') !== null);
  const turns = (): readonly { id: string; session_id: string; idx: number; prompt: string }[] =>
    client.entities.list<{ id: string; session_id: string; idx: number; prompt: string }>('turn')().filter((x) => task.id.endsWith(x.session_id));
  return { sent, turns };
}

const box = (): string => document.querySelector<HTMLTextAreaElement>('[data-part~="reply.input"], [data-kit="composer"] textarea')?.value ?? '';

test('a_message_offers_it_only_once_its_switched_on', async () => {
  await openTask(false);
  expect(part('turn.rewind')).toBeNull();
});

test('it_asks_first_and_the_files_stay_unless_picked', async () => {
  const { sent, turns } = await openTask(true);
  await until(() => part('turn.rewind') !== null);
  const before = turns().length;
  const last = turns().toSorted((a, b) => a.idx - b.idx).at(-1);
  [...document.querySelectorAll<HTMLElement>('[data-part~="turn.rewind"]')].at(-1)?.click();
  await until(() => part('rewind.go') !== null);
  expect(part('rewind.lost'), 'nothing is said to be lost while the files stay').toBeNull();
  expect(sent.some((c) => c.id === 'runtime.rewind')).toBe(false);
  document.querySelector<HTMLInputElement>('[data-part~="rewind.body"] input[value="back"]')?.click();
  await until(() => part('rewind.lost') !== null);
  expect(part('rewind.lost')?.textContent).toMatch(/4 files’ changes since then, yours included, 1 commit.*src\/session\.ts/);
  expect(part('rewind.go')?.textContent).toMatch(/put files back/);
  document.querySelector<HTMLInputElement>('[data-part~="rewind.body"] input[value="keep"]')?.click();
  await until(() => part('rewind.lost') === null);
  part('rewind.go')?.click();
  await until(() => part('task.takenOut') !== null && part('rewind.modal') === null);
  expect(sent.find((c) => c.id === 'runtime.rewind')?.args).toMatchObject({ files: false, stop: false });
  expect(turns().length).toBe(before - 1);
  expect(part('split.placeholder'), 'what stayed is still drawn').toBeNull();
  await until(() => box() === last?.prompt);
  part('task.takenOut.back')?.click();
  await until(() => turns().length === before && part('task.takenOut') === null);
  await until(() => box() === '');
});
