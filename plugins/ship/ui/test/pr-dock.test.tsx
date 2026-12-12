// @vitest-environment happy-dom
// Owner 2026-12-03 (pick A): on a phone the task's PR card sat over the turns and scrolled away with them, so a long
// task hid its PR and Merge ("I need to scroll up to see this"). There the PR is one line on the reply box
// (wisp.ship.dock, `shell.task:foot`) with Merge, and the strip over the turns draws nothing; a computer keeps the strip.
import { afterEach, expect, test } from 'vitest';
import { render } from 'solid-js/web';
import { createScope, interpret, realTimers, signal, type Nav } from '@wisp/client';
import { ShellProvider } from '@wisp/shell';
import { KitProvider } from '@wisp/ui';
import PrStrip from '../src/PrStrip.tsx';
import PrDock from '../src/PrDock.tsx';
import RunDock from '../src/RunDock.tsx';
import '../src/i18n/lazy.ts';

afterEach(() => {
  document.body.innerHTML = '';
});

const KEY = 'laptop:s1';
const PR = { number: 42, url: 'https://github.com/o/r/pull/42', title: 'Fix add', state: 'OPEN', checks: { fail: 0, pending: 0, pass: 2 } };

function mount(phone: boolean, runs: readonly unknown[] = []): { readonly host: HTMLElement; readonly stop: () => void } {
  const nav = signal<Nav>({ main: { kind: 'task', id: KEY }, side: { kind: 'none' }, overlays: [], layout: 'split' } as unknown as Nav);
  const session = signal<unknown>({ id: 's1', state: 'done', pr: PR, branch: 'wisp/fix-add', ...(runs.length && { runs }) });
  const none = signal<unknown>(undefined);
  const client = {
    id: 'wisp.ship',
    home: 'laptop',
    scope: createScope('test', realTimers),
    machine: (def: never, ctx: never, owner?: never) => interpret(def, owner ?? client.scope, ctx),
    entities: { row: (kind: string) => (kind === 'session' ? session : none), list: () => signal([]), peek: () => undefined },
    run: async () => null,
    navigate: () => undefined,
    watch: () => undefined,
  };
  const shell = { nav, client: { nav: { nav } }, t: (k: string) => k, toast: { show: () => undefined, error: () => undefined }, platform: { openExternal: () => undefined, phone }, navigate: () => undefined };
  const host = document.createElement('div');
  document.body.append(host);
  const stop = render(
    () => (
      <KitProvider t={(k) => k}>
        <ShellProvider value={shell as never}>
          <PrStrip client={client as never} config={undefined as never} id={KEY} />
          <PrDock client={client as never} config={undefined as never} id={KEY} />
          <RunDock client={client as never} config={undefined as never} id={KEY} />
        </ShellProvider>
      </KitProvider>
    ),
    host,
  );
  return { host, stop: () => (stop(), client.scope.dispose()) };
}

test('on_a_phone_the_pr_is_one_line_on_the_reply_box_with_merge_and_not_over_the_turns', () => {
  const { host, stop } = mount(true);
  // the strip over the turns gives way: it scrolled away with them
  expect(host.querySelector('[data-part="pr.strip"]')).toBeNull();
  const dock = host.querySelector('[data-part="pr.dock"]');
  expect(dock).not.toBeNull();
  expect(dock?.textContent).toContain('#42');
  // Merge is on the line itself, one tap wherever the reader is in the task
  expect(host.querySelector('[data-part="pr.dock.merge"]')).not.toBeNull();
  stop();
});

test('on_a_computer_the_strip_stays_over_the_turns_and_nothing_docks', () => {
  const { host, stop } = mount(false);
  expect(host.querySelector('[data-part="pr.strip"]')).not.toBeNull();
  expect(host.querySelector('[data-part="pr.dock"]')).toBeNull();
  stop();
});

test('on_a_phone_the_runs_ride_as_chips_on_the_prs_line_not_a_second_card', () => {
  // owner 2026-12-12 (pick B): a PR card and a run card over the reply box took two lines; now one line of chips
  const deploy = { repo: 'o/r', id: 9, number: 47, attempt: 1, workflow: 'Deploy', title: '', event: 'push', branch: 'main', sha: 'a1b2c3d', url: '', status: 'completed', conclusion: 'failure', createdAt: '', startedAt: '', updatedAt: '', wake: true, woke: 0, checkedAt: 0, attachedAt: 1, jobs: [] };
  const { host, stop } = mount(true, [deploy]);
  const chips = [...host.querySelectorAll('[data-part="pr.dock.chip"]')];
  expect(chips.map((c) => c.textContent)).toEqual(['#42', 'Deploy']);
  expect(chips.map((c) => c.getAttribute('data-tone'))).toEqual(['good', 'bad']);
  expect(host.querySelector('[data-part="pr.dock.hit"]')?.getAttribute('aria-label')).toBe('PR #42, 1 run');
  expect(host.querySelector('[data-part="pr.dock.merge"]')).not.toBeNull();
  // the run's own line gives way to the PR's
  expect(host.querySelector('[data-part="ship.runDock"]')).toBeNull();
  stop();
});
