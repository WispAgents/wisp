// @vitest-environment happy-dom
// Settings → Sandboxes → Destinations (ADR-0192 §7, mock A): one row per destination with its state, Set up on one not
// set up (its failed step said on the row, not in a toast), and Add destination: a provider, its fields, keys apart
// from the settings, then its setup's steps in the dialog. The `sandbox.byoc` switch heads the group, off or on.
import { afterEach, expect, test, vi } from 'vitest';
import { render } from 'solid-js/web';
import { createScope, signal, type Timers } from '@wisp/client';
import { ShellProvider } from '@wisp/shell';
import { KitProvider } from '@wisp/ui';
import { Destinations } from '../src/Destinations.tsx';
import type { DestList, DestView, ProviderView } from '../src/dest-commands.ts';

afterEach(() => {
  document.body.innerHTML = '';
});

async function until(ok: () => boolean, ms = 15_000): Promise<void> {
  const end = performance.now() + ms;
  while (!ok() && performance.now() < end) await new Promise((r) => setTimeout(r, 0));
}

const timers: Timers = { now: () => 0, setTimeout: (fn) => setTimeout(fn, 0), clearTimeout: (h) => clearTimeout(h as never) };

const dest = (over: Partial<DestView>): DestView => ({
  name: 'mac',
  provider: 'sbx',
  label: 'Docker Sandboxes',
  config: {},
  secrets: [],
  bootstrappedAt: 1,
  active: 1,
  maxSandboxes: 5,
  maxLifetimeHours: 24,
  default: true,
  missing: false,
  ...over,
});

const aws: ProviderView = {
  id: 'aws',
  label: 'AWS (ECS Fargate)',
  local: false,
  fields: [
    { key: 'region', label: 'Region', secret: false, optional: false, default: 'us-east-1' },
    { key: 'access_key_id', label: 'Access key ID', secret: true, optional: false },
  ],
  detected: { config: { region: 'eu-west-1' }, found: 'profile work' },
};

function mount(run: (id: string, a: Record<string, unknown>) => Promise<unknown>, gridOn = false, on = true) {
  const calls: { id: string; args: Record<string, unknown> }[] = [];
  const byoc = signal<{ value: boolean } | undefined>(on ? { value: true } : undefined);
  const client = {
    home: 'laptop',
    scope: createScope('test', timers),
    entities: { row: (_kind: string, key: string) => (key === 'laptop:sandbox.byoc' ? byoc : signal(undefined)) },
    run: (cmd: { id: string }, args: Record<string, unknown>) => {
      calls.push({ id: cmd.id, args });
      return run(cmd.id, args);
    },
  };
  const shell = { platform: { openExternal: vi.fn() }, toast: { show: vi.fn() } };
  const changed = vi.fn();
  const host = document.createElement('div');
  document.body.append(host);
  const stop = render(
    () => (
      <KitProvider t={(k) => k}>
        <ShellProvider value={shell as never}>
          <Destinations client={client as never} gridOn={gridOn} onChange={changed} />
        </ShellProvider>
      </KitProvider>
    ),
    host,
  );
  const rows = (): string[] => [...host.querySelectorAll('[data-part="sandbox.dest.row"]')].map((r) => r.textContent ?? '');
  const button = (text: string): HTMLButtonElement | undefined =>
    [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === text) as HTMLButtonElement | undefined;
  const type = (label: string, v: string): void => {
    const el = document.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
    el.value = v;
    el.dispatchEvent(new Event('input', { bubbles: true }));
  };
  return { host, calls, rows, button, type, stop, changed, byoc };
}

test('sandbox.byoc off: only its switch, nothing asked; switched on, the destinations come', async () => {
  // the server has the setting only once settings.set answers: a list asked before that says `on: false`
  let stored = false;
  let store: () => void = () => undefined;
  const p = mount(
    (id) => {
      if (id === 'settings.set') return new Promise((r) => (store = () => ((stored = true), r({}))));
      if (id === 'sandbox.dest.list') return Promise.resolve({ on: stored, default: null, destinations: stored ? [dest({})] : [] } satisfies DestList);
      return Promise.resolve({});
    },
    false,
    false,
  );
  await new Promise((r) => setTimeout(r, 0));
  const sw = (): HTMLInputElement | null => p.host.querySelector<HTMLInputElement>('[data-part="sandbox.byoc"] input[type="checkbox"], [data-part="sandbox.byoc"] [role="switch"]');
  expect(sw(), 'the switch is where Settings search and the server send people').not.toBeNull();
  expect(p.calls.filter((c) => c.id === 'sandbox.dest.list'), 'off: nothing asked').toEqual([]);
  expect(p.host.querySelector('[data-part="sandbox.dest.add"]')).toBeNull();
  expect(p.rows()).toEqual([]);
  sw()!.click();
  expect(p.calls.find((c) => c.id === 'settings.set')?.args).toEqual({ peer: 'laptop', key: 'sandbox.byoc', value: true });
  p.byoc({ value: true }); // the optimistic patch: the list is asked before the server has it
  await until(() => p.calls.filter((c) => c.id === 'sandbox.dest.list').length === 1);
  await new Promise((r) => setTimeout(r, 0));
  expect(p.rows()).toEqual([]);
  store();
  await until(() => p.rows().length === 1);
  expect(p.host.querySelector('[data-part="sandbox.dest.add"]')).not.toBeNull();
  p.stop();
});

test('each destination says its state; one not set up offers Set up, and a failed step shows on its row', async () => {
  const list: DestList = { on: true, default: 'mac', destinations: [dest({}), dest({ name: 'cf', provider: 'cloudflare', label: 'Cloudflare', bootstrappedAt: null, default: false, active: 0 })] };
  let setup: (v: unknown) => void = () => undefined;
  const p = mount((id) => {
    if (id === 'sandbox.dest.list') return Promise.resolve(list);
    if (id === 'sandbox.dest.setup') return new Promise((r) => (setup = r));
    return Promise.resolve({});
  }, true);
  await until(() => p.rows().length === 2);
  expect(p.host.querySelector('[data-part="sandbox.dest.grid"]')?.textContent).toContain('wisp Grid');
  expect(p.rows()[0]).toContain('Default');
  expect(p.rows()[0]).toContain('Docker Sandboxes · 1 of 5 running');
  expect(p.rows()[1]).toContain('Not set up yet');
  const row = [...p.host.querySelectorAll('[data-part="sandbox.dest.row"]')][1]!;
  row.querySelector<HTMLButtonElement>('[data-part="sandbox.dest.setup"]')!.click();
  expect(p.rows()[1], 'at once').toContain('Setting up…');
  setup({ destination: list.destinations[1], steps: [{ id: 'worker', label: 'Router Worker', state: 'failed', detail: 'API token lacks Workers Scripts:Edit' }] });
  await until(() => row.querySelector('[data-part="sandbox.dest.note"]') !== null);
  expect(row.querySelector('[data-part="sandbox.dest.note"]')?.textContent).toBe('Router Worker: API token lacks Workers Scripts:Edit');
  expect(p.calls.find((c) => c.id === 'sandbox.dest.setup')?.args).toEqual({ peer: 'laptop', name: 'cf' });
  p.stop();
});

test('Add destination: what was found first, the key apart from the settings, then its setup steps', async () => {
  const docker: ProviderView = { id: 'docker', label: 'Docker', local: true, fields: [] };
  const p = mount(async (id) => {
    if (id === 'sandbox.dest.list') return { on: true, default: null, destinations: [] } satisfies DestList;
    if (id === 'sandbox.providers') return { providers: [docker, aws] };
    if (id === 'sandbox.dest.add') return dest({ name: 'aws' });
    if (id === 'sandbox.dest.setup') return { destination: dest({ name: 'aws' }), steps: [{ id: 'account', label: 'Account checked', state: 'done' }, { id: 'net', label: 'Network found', state: 'done' }] };
    return {};
  });
  await until(() => p.host.querySelector('[data-part="sandbox.dest.add"]') !== null);
  p.host.querySelector<HTMLButtonElement>('[data-part="sandbox.dest.add"]')!.click();
  await until(() => document.querySelectorAll('[data-part="sandbox.add.providers"] input').length === 2);
  const tiles = [...document.querySelectorAll<HTMLInputElement>('[data-part="sandbox.add.providers"] input')];
  expect(tiles.map((x) => x.value), 'found on this computer first').toEqual(['aws', 'docker']);
  expect(document.querySelector('[data-part="sandbox.add.providers"]')?.textContent).toContain('Found: profile work');
  tiles[0]!.click();
  await until(() => document.querySelector('input[aria-label="Region"]') !== null);
  expect(document.querySelector<HTMLInputElement>('input[aria-label="Name"]')?.value).toBe('aws');
  expect(document.querySelector<HTMLInputElement>('input[aria-label="Region"]')?.value, 'what it found').toBe('eu-west-1');
  expect(document.querySelector<HTMLInputElement>('input[aria-label="Access key ID"]')?.type).toBe('password');
  const go = (): HTMLButtonElement => document.querySelector<HTMLButtonElement>('[data-part="sandbox.add.go"]')!;
  expect(go().disabled, 'the key is still missing').toBe(true);
  p.type('Access key ID', 'AKIA-secret');
  go().click();
  await until(() => document.querySelector('[data-part="sandbox.add.steps"]')?.textContent?.includes('Network found') === true);
  const add = p.calls.find((c) => c.id === 'sandbox.dest.add')!.args;
  expect(add).toEqual({ peer: 'laptop', name: 'aws', provider: 'aws', config: { region: 'eu-west-1' }, secrets: { access_key_id: 'AKIA-secret' } });
  expect(JSON.stringify(add['config'])).not.toContain('AKIA');
  expect(p.calls.find((c) => c.id === 'sandbox.dest.setup')?.args).toEqual({ peer: 'laptop', name: 'aws' });
  expect(p.changed).toHaveBeenCalled();
  p.stop();
});

test('Back leaves nothing picked: the same provider opens its form again, with nothing typed kept', async () => {
  const p = mount(async (id) => {
    if (id === 'sandbox.dest.list') return { on: true, default: null, destinations: [] } satisfies DestList;
    if (id === 'sandbox.providers') return { providers: [aws] };
    return {};
  });
  await until(() => p.host.querySelector('[data-part="sandbox.dest.add"]') !== null);
  p.host.querySelector<HTMLButtonElement>('[data-part="sandbox.dest.add"]')!.click();
  const tile = (): HTMLInputElement | null => document.querySelector<HTMLInputElement>('[data-part="sandbox.add.providers"] input');
  await until(() => tile() !== null);
  tile()!.click();
  await until(() => document.querySelector('input[aria-label="Access key ID"]') !== null);
  p.type('Access key ID', 'AKIA-secret');
  expect(document.querySelector('[data-part="sandbox.add.key"]'), 'no token url: no Make a key').toBeNull();
  document.querySelector<HTMLButtonElement>('[data-part="sandbox.add.back"]')!.click();
  await until(() => tile() !== null);
  expect(tile()!.checked).toBe(false);
  tile()!.click();
  await until(() => document.querySelector('input[aria-label="Access key ID"]') !== null);
  expect(document.querySelector<HTMLInputElement>('input[aria-label="Access key ID"]')!.value, 'the key typed before is gone').toBe('');
  p.stop();
});
