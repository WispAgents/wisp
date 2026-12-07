// The owner's 2026-12-07 report: a task started in a sandbox couldn't be stopped while its sandbox came up. Its page has
// Cancel (preparing or waiting for Claude's sign-in), and its row in the list a right-click menu with Cancel; both run
// `sandbox.dismiss`, which stops the launch and deletes the sandbox it made.
import { afterEach, expect, test } from 'vitest';
import { render } from 'solid-js/web';
import { signal } from '@wisp/client';
import { ShellProvider } from '@wisp/shell';
import { KitProvider } from '@wisp/ui';
import Launching from '../src/Launching.tsx';
import { menuOf } from '../src/LaunchRows.tsx';
import type { LaunchRow } from '../src/launches.ts';

afterEach(() => {
  document.body.innerHTML = '';
});

const row = (over: Partial<LaunchRow>): LaunchRow => ({ id: 'l1', title: 'Fix the build', state: 'preparing', step: 'wake', at: 1, agent: 'claude', ...over });

function mount(r: LaunchRow) {
  const launch = signal<LaunchRow | undefined>(r);
  const none = signal(undefined);
  const scope = { child: () => scope, dispose: () => undefined };
  const ran: { id: string; args: unknown }[] = [];
  const went: unknown[] = [];
  const client = {
    home: 'laptop',
    scope,
    watch: () => undefined,
    entities: { row: (_kind: string, key: string) => (key === 'laptop:l1' ? launch : none) },
    run: async (cmd: { id: string }, args: unknown) => {
      ran.push({ id: cmd.id, args });
      return {};
    },
    navigate: (to: unknown) => went.push(to),
  };
  const shell = { platform: { openExternal: () => undefined }, toast: { show: () => undefined } };
  const host = document.createElement('div');
  document.body.append(host);
  render(
    () => (
      <KitProvider t={(k) => k}>
        <ShellProvider value={shell as never}>
          <Launching client={client as never} params={{ id: 'l1' } as never} />
        </ShellProvider>
      </KitProvider>
    ),
    host,
  );
  return { host, ran, went };
}

test('a_launch_coming_up_is_cancelled_from_its_page', async () => {
  const { host, ran, went } = mount(row({}));
  await Promise.resolve();
  const cancel = host.querySelector<HTMLElement>('[data-part="sandbox.launching.cancel"]');
  expect(cancel?.textContent).toBe('Cancel');
  cancel?.click();
  expect(ran).toEqual([{ id: 'sandbox.dismiss', args: { peer: 'laptop', id: 'l1' } }]);
  expect(went).toEqual([{ t: 'home' }]);
});

test('a_launch_waiting_for_the_sign_in_can_be_cancelled_too', async () => {
  const { host } = mount(row({ state: 'signin', step: '' }));
  await Promise.resolve();
  expect(host.querySelector('[data-part="sandbox.launching.cancel"]')).not.toBeNull();
});

test('a_failed_launch_has_try_again_and_dismiss_not_cancel', async () => {
  const { host } = mount(row({ state: 'failed', error: 'no machine answered' }));
  await Promise.resolve();
  expect(host.querySelector('[data-part="sandbox.launching.cancel"]')).toBeNull();
});

test('a_launch_rows_right_click_menu_offers_cancel_while_it_comes_up', () => {
  expect(menuOf(row({})).map((e) => ('value' in e ? e.value : ''))).toEqual(['cancel']);
  expect(menuOf(row({ state: 'signin', step: '' })).map((e) => ('value' in e ? e.value : ''))).toEqual(['cancel']);
  expect(menuOf(row({ state: 'failed' })).map((e) => ('value' in e ? e.value : ''))).toEqual(['retry', 'dismiss']);
  expect(menuOf(undefined)).toEqual([]);
});
