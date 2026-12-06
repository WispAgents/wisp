// @vitest-environment happy-dom
// IOS-16: New task's Send while its computer can't be reached (a cloud box waking or crash-looping, a laptop asleep)
// must not look started. The outbox keeps the command and sends it once the computer is back (ADR-0065 §4); until then
// the task's page says it waits to send, with no working panel, timer or Stop for a run that never began.
import { afterEach, expect, test } from 'vitest';
import { createClient, entityKey, peerId, type EntityKey, type Transport } from '@wisp/client';
import { createShell, nullPlatform, type ShellWindow } from '@wisp/shell';
import { create } from '@wisp/shell/pure';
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

test('a_new_task_sent_while_its_computer_is_away_waits_to_send_and_starts_once_it_is_back', async () => {
  const mock = createMockPeer({ epoch: 'e1' });
  const mem = memTransport(mock);
  // the computer's link: down until the test brings it back
  let up = false;
  const transport: Transport = {
    ...mem,
    connect: (params, signal) => {
      if (!up) throw new Error('Load failed');
      return mem.connect(params, signal);
    },
    post: (m, signal) => (up ? mem.post(m, signal) : Promise.reject(new Error('Load failed'))),
  };
  const home = peerId('local');
  const client = createClient({ clientId: 'c1', build: 't', home, width: 390 });
  const shell = createShell({ client, toaster: createToaster(), platform: nullPlatform({ kind: 'browser' }), home, window: window as unknown as ShellWindow });
  for (const { def } of pluginUis()) if (def) shell.register(def);
  await client.start([{ peer: home, name: 'mock', transport }]);
  const root = document.createElement('div');
  document.body.append(root);
  const stop = shell.render(root);
  stops.push(() => {
    stop();
    shell.dispose();
  });
  await until(() => client.peers.status(home)().kind === 'unreachable');
  expect(client.peers.status(home)().kind).toBe('unreachable');

  // New task's command, as Send runs it, and its page opened at once
  const id = entityKey(home, 'unsent-1');
  void client.commands.run(create, { peer: home, id, prompt: 'Reply with hi', agent: 'claude', mode: 'auto', at: Date.now() }).catch(() => undefined);
  client.nav.navigate({ t: 'openTask', id: id as EntityKey as never });
  const text = (): string => root.textContent ?? '';
  await until(() => text().includes("isn't connected"));
  expect(text()).toContain("Waiting to send: mock isn't connected");
  expect(root.querySelector('[data-part~="task.working"]'), 'no working panel for a run that never began').toBeNull();
  expect(root.querySelector('[data-part~="task.stop"]'), 'no Stop').toBeNull();

  // back: the outbox sends it, the run starts and the page shows it working
  up = true;
  client.peers.reconnect(home);
  await until(() => client.peers.status(home)().kind === 'online' && !text().includes("isn't connected"));
  expect(text()).not.toContain("isn't connected");
  expect(client.entities.row<{ title: string }>('session', id)()?.title).toBe('Reply with hi');
});
