// @vitest-environment happy-dom
// Clicking Check in now on a crew member shows pending state while in flight, opens the started
// check-in task on both the phone apps (Android and iOS Wakes tab) and the desktop/web member page
// (dock and How they work tab), and toasts when the member is busy and the check-in was queued
// instead of silently doing nothing.
import { afterEach, expect, test } from 'vitest';
import { createClient, peerId, type Client } from '@wisp/client';
import { createShell, nullPlatform, type Platform, type ShellWindow } from '@wisp/shell';
import { createToaster } from '@wisp/ui';
import { COMMANDS } from '../dev/mock-commands.ts';
import { createMockPeer, type MockTimers } from '../dev/mock-peer.ts';
import { memTransport } from '../dev/mem-transport.ts';
import { pluginUis } from '../src/plugins.ts';
import { until } from './until.ts';

const timers: MockTimers = { now: () => Date.now(), setTimeout: () => undefined, clearTimeout: () => undefined };

let stops: (() => void)[] = [];
afterEach(() => {
  for (const s of stops) s();
  stops = [];
  document.documentElement.removeAttribute('data-platform');
  document.body.innerHTML = '';
});

const PLUGINS = new Set(['wisp.crew', 'wisp.shell-list', 'wisp.shell-task']);

async function start(
  platform: Platform,
  opts: { width?: number; queued?: boolean } = {},
): Promise<{
  client: Client;
  toasts: string[];
  sent: { cmd: string; args: Record<string, unknown> }[];
}> {
  const mock = createMockPeer({ epoch: 'e1', crew: true, timers });
  const sent: { cmd: string; args: Record<string, unknown> }[] = [];
  mock.handle('crew.checkin', (a, ctx) => {
    sent.push({ cmd: 'crew.checkin', args: a as Record<string, unknown> });
    if (opts.queued) return { ops: [], result: { queued: 'q-1', position: 1 } };
    const fn = COMMANDS['crew.checkin'];
    return fn ? fn(a, ctx) : { ops: [] };
  });
  const home = peerId('local');
  const toasts: string[] = [];
  const raw = createToaster();
  const toaster = {
    ...raw,
    show: (msg: string, o?: Parameters<typeof raw.show>[1]) => (toasts.push(msg), raw.show(msg, o)),
  };
  const client = createClient({ clientId: 'c1', build: 't', home, width: opts.width ?? (platform.phone ? 390 : 1280) });
  const shell = createShell({
    client,
    toaster,
    platform,
    home,
    window: window as unknown as ShellWindow,
  });
  for (const { def } of pluginUis()) if (def && PLUGINS.has(def.id)) shell.register(def);
  await client.start([{ peer: home, name: 'mock', transport: memTransport(mock) }]);
  const root = document.createElement('div');
  document.body.append(root);
  const stop = shell.render(root);
  stops.push(() => {
    stop();
    shell.dispose();
  });
  return { client, toasts, sent };
}

const phone = (kind: 'android' | 'ios'): Platform => nullPlatform({ kind, phone: true, mobile: true });
const q = (sel: string): HTMLElement | null => document.querySelector<HTMLElement>(sel);

for (const look of ['android', 'ios'] as const) {
  test(`phone_${look}_check_in_now_on_wakes_opens_the_started_task`, async () => {
    const { client, sent } = await start(phone(look));
    client.nav.navigate({ t: 'openCrew', id: 'local:crew:ada' as never });
    await until(() => q('[data-part~="crew.phone.tabs"]') !== null);
    const wakes = [...document.querySelectorAll<HTMLElement>('[data-part~="crew.phone.tabs"] [role="tab"]')].find((e) => e.textContent?.startsWith('Wakes'));
    wakes?.click();
    await until(() => q('[data-part~="crew.phone.checkin"]') !== null);
    const btn = q('[data-part~="crew.phone.checkin"]');
    btn?.click();
    expect(btn?.getAttribute('aria-busy')).toBe('true');
    await until(() => client.nav.nav().main.kind === 'task');
    expect(sent).toEqual([{ cmd: 'crew.checkin', args: { id: 'crew:ada' } }]);
    const main = client.nav.nav().main;
    expect(main.kind).toBe('task');
    if (main.kind === 'task') expect(main.id).toMatch(/^local:/);
  });
}

test('phone_check_in_now_shows_toast_when_member_is_busy_and_checkin_is_queued', async () => {
  const { client, toasts, sent } = await start(phone('android'), { queued: true });
  client.nav.navigate({ t: 'openCrew', id: 'local:crew:ada' as never });
  await until(() => q('[data-part~="crew.phone.tabs"]') !== null);
  const wakes = [...document.querySelectorAll<HTMLElement>('[data-part~="crew.phone.tabs"] [role="tab"]')].find((e) => e.textContent?.startsWith('Wakes'));
  wakes?.click();
  await until(() => q('[data-part~="crew.phone.checkin"]') !== null);
  q('[data-part~="crew.phone.checkin"]')?.click();
  await until(() => sent.length === 1 && toasts.length > 0);
  expect(client.nav.nav().main.kind).toBe('crew');
  expect(toasts[0]).toContain('Ada');
  expect(toasts[0]).toContain('queued');
});

test('desktop_check_in_now_in_dock_opens_the_started_task', async () => {
  const { client, sent } = await start(nullPlatform());
  client.nav.navigate({ t: 'openCrew', id: 'local:crew:ada' as never });
  await until(() => q('[data-part~="crew.dock.checkin"]') !== null);
  const btn = q('[data-part~="crew.dock.checkin"]');
  btn?.click();
  expect(btn?.getAttribute('aria-busy')).toBe('true');
  await until(() => client.nav.nav().main.kind === 'task');
  expect(sent).toEqual([{ cmd: 'crew.checkin', args: { id: 'crew:ada' } }]);
  const main = client.nav.nav().main;
  expect(main.kind).toBe('task');
  if (main.kind === 'task') expect(main.id).toMatch(/^local:/);
});

test('desktop_check_in_now_on_how_tab_opens_the_started_task', async () => {
  const { client, sent } = await start(nullPlatform());
  client.nav.navigate({ t: 'openCrew', id: 'local:crew:ada' as never });
  await until(() => q('[data-kit="crew-view"]') !== null);
  const how = [...document.querySelectorAll<HTMLElement>('[data-kit="cv-tabs"] [role="tab"]')].find((e) => e.textContent?.includes('How they work'));
  how?.click();
  await until(() => q('[data-part="crew.actions"] button[title="Check in now"]') !== null);
  q('[data-part="crew.actions"] button[title="Check in now"]')?.click();
  await until(() => client.nav.nav().main.kind === 'task');
  expect(sent).toEqual([{ cmd: 'crew.checkin', args: { id: 'crew:ada' } }]);
});

test('desktop_check_in_now_shows_toast_when_queued', async () => {
  const { client, toasts, sent } = await start(nullPlatform(), { queued: true });
  client.nav.navigate({ t: 'openCrew', id: 'local:crew:ada' as never });
  await until(() => q('[data-part~="crew.dock.checkin"]') !== null);
  q('[data-part~="crew.dock.checkin"]')?.click();
  await until(() => sent.length === 1 && toasts.length > 0);
  expect(client.nav.nav().main.kind).toBe('crew');
  expect(toasts[0]).toContain('queued');
});
