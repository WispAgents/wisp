// @vitest-environment happy-dom
// Feedback audit 2026-12-04 (design/feedback.md): Auto's "Never pick X for Y tasks" says so on the press, not once
// router.view has answered; and a router.view that fails writes nothing, where it wrote the one new rule as the whole
// list and dropped every rule already on it.
import { afterEach, expect, test } from 'vitest';
import { createClient, defineCommand, entityKey, peerId, type PeerId } from '@wisp/client';
import { createShell, nullPlatform, type ShellWindow } from '@wisp/shell';
import { createToaster } from '@wisp/ui';
import { createMockPeer } from '../dev/mock-peer.ts';
import { memTransport } from '../dev/mem-transport.ts';
import { until } from './until.ts';

// Settings' own write, as Settings → Auto sends it: Auto is on, so New task starts on it and shows its pick
const setSetting = defineCommand<{ peer: string; key: string; value: unknown }>({
  id: 'settings.set',
  owner: (a) => a.peer,
  optimistic: (_b, a) => [{ e: 'setting', id: entityKey(a.peer as PeerId, a.key), op: 'upsert', v: { key: a.key, value: a.value, locked_by: null } as never }],
});

let stops: (() => void)[] = [];
afterEach(() => {
  for (const s of stops) s();
  stops = [];
  document.body.innerHTML = '';
});

async function home(): Promise<{ root: HTMLElement; mock: ReturnType<typeof createMockPeer>; said: string[]; errors: string[]; sets: unknown[] }> {
  const mock = createMockPeer({ epoch: 'e1', harnesses: true });
  const sets: unknown[] = [];
  mock.handle('router.view', () => ({ ops: [], result: { settings: { blocked: ['codex:gpt-5:docs'] } } }));
  mock.handle('router.set', (a) => (sets.push(a), { ops: [], result: {} }));
  const said: string[] = [];
  const errors: string[] = [];
  const toaster = createToaster();
  const spy = { ...toaster, show: (m: string, o?: never) => (said.push(m), toaster.show(m, o)), error: (m: string) => (errors.push(m), toaster.error(m)) };
  const id = peerId('local');
  const client = createClient({ clientId: 'c1', build: 't', home: id, width: 1440 });
  const shell = createShell({ client, toaster: spy, platform: nullPlatform({ kind: 'browser' }), home: id, window: window as unknown as ShellWindow });
  await client.start([{ peer: id, name: 'mock', transport: memTransport(mock) }]);
  await client.commands.run(setSetting, { peer: id, key: 'runtime.auto', value: true });
  const root = document.createElement('div');
  document.body.append(root);
  const stop = shell.render(root);
  stops.push(() => {
    stop();
    shell.dispose();
  });
  await until(() => root.querySelector('[data-part="launcher.autoPreview"]') !== null);
  root.querySelector<HTMLElement>('[data-part="launcher.autoPreview"]')?.click();
  await until(() => document.querySelector<HTMLElement>('[data-part="autoPreview.never"]') !== null);
  return { root, mock, said, errors, sets };
}

test('never_pick_says_so_on_the_press_feedback_audit', async () => {
  const { root, said, sets } = await home();
  document.querySelector<HTMLElement>('[data-part="autoPreview.never"]')?.click();
  // the same tick as the press, before router.view has answered
  expect(said.some((m) => m.startsWith('Auto won’t pick'))).toBe(true);
  // the rule is added to the list as it was
  await until(() => sets.length > 0);
  expect((sets[0] as { blocked: string[] }).blocked[0]).toBe('codex:gpt-5:docs');
  expect((sets[0] as { blocked: string[] }).blocked).toHaveLength(2);
}, 30_000);

test('a_failed_read_writes_nothing_so_no_rule_is_lost_feedback_audit', async () => {
  const { root, mock, errors, sets } = await home();
  mock.failNext('router.view');
  document.querySelector<HTMLElement>('[data-part="autoPreview.never"]')?.click();
  await until(() => errors.some((m) => m.includes('nothing changed')));
  expect(sets).toEqual([]);
}, 30_000);
