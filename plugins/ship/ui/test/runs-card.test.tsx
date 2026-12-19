// @vitest-environment happy-dom
// ADR-0176 (owner's pick B, 2026-12-05): a task's GitHub Actions runs in a Runs card under the PR card on a computer,
// and as one line on the reply box on a phone (wisp.ship.runDock) that opens the same cards in a sheet. The Wake switch
// changes at once and runs ship.run_wake with the run's `owner/repo#id`.
import { afterEach, expect, test } from 'vitest';
import { render } from 'solid-js/web';
import { createScope, interpret, realTimers, signal, type Nav } from '@wisp/client';
import { ShellProvider } from '@wisp/shell';
import { KitProvider } from '@wisp/ui';
import RunsCard from '../src/RunsCard.tsx';
import RunDock from '../src/RunDock.tsx';
import type { AttachedRun } from '../src/types.ts';
import '../src/i18n/lazy.ts';

afterEach(() => {
  document.body.innerHTML = '';
});

const KEY = 'laptop:s1';
const job = (id: number, name: string, status: string, conclusion = '', failedStep?: string) => ({ id, name, status, conclusion, startedAt: '', completedAt: '', url: `https://github.com/o/r/actions/runs/7/job/${id}`, ...(failedStep && { failedStep }) });
const run = (over: Partial<AttachedRun>): AttachedRun => ({
  repo: 'o/r', id: 7, number: 48, attempt: 1, workflow: 'Release', title: 'release 2.4.0', event: 'push', branch: 'main', sha: 'a1b2c3d4', url: 'https://github.com/o/r/actions/runs/7',
  status: 'in_progress', conclusion: '', createdAt: '', startedAt: '', updatedAt: '', wake: true, woke: 0, checkedAt: 0, attachedAt: 2,
  jobs: [job(1, 'build', 'completed', 'success'), job(2, 'test', 'completed', 'success'), job(3, 'publish', 'in_progress')], ...over,
});

function mount(phone: boolean, runs: readonly AttachedRun[]) {
  const nav = signal<Nav>({ main: { kind: 'task', id: KEY }, side: { kind: 'none' }, overlays: [], layout: 'split' } as unknown as Nav);
  const session = signal<unknown>({ id: 's1', state: 'done', runs });
  const none = signal<unknown>(undefined);
  const ran: { id: string; args: unknown }[] = [];
  const client = {
    id: 'wisp.ship',
    home: 'laptop',
    scope: createScope('test', realTimers),
    machine: (def: never, ctx: never, owner?: never) => interpret(def, owner ?? client.scope, ctx),
    entities: { row: (kind: string) => (kind === 'session' ? session : none), list: () => signal([]), peek: () => undefined },
    run: async (cmd: { id: string }, args: unknown) => (ran.push({ id: cmd.id, args }), null),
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
          <RunsCard client={client as never} config={undefined as never} id={KEY} />
          <RunDock client={client as never} config={undefined as never} id={KEY} />
        </ShellProvider>
      </KitProvider>
    ),
    host,
  );
  return { host, ran, stop: () => (stop(), client.scope.dispose()) };
}

test('on_a_computer_each_run_is_a_card_with_its_jobs_passed_ones_folded_and_nothing_docks', () => {
  const failed = run({ id: 9, number: 47, workflow: 'Deploy', status: 'completed', conclusion: 'failure', attachedAt: 1, jobs: [job(5, 'upload', 'completed', 'failure', 'wrangler deploy')] });
  const { host, stop } = mount(false, [failed, run({})]);
  const cards = host.querySelectorAll('[data-part="ship.run"]');
  // a heading says these are runs, not more PRs, and how many
  expect(host.querySelector('[data-part="ship.runs.head"]')?.textContent).toBe('GitHub Actions runs2');
  // newest attached first
  expect([...cards].map((c) => c.querySelector('[data-part="ship.run.row"]')?.textContent)).toEqual([expect.stringMatching(/^Release · run #48/), expect.stringMatching(/^Deploy · run #47/)]);
  // the two passed jobs fold into one line; the running one stays in sight
  expect([...cards[0]!.querySelectorAll('[data-part="ship.run.job"]')].map((j) => j.textContent)).toEqual([expect.stringContaining('publish')]);
  expect(cards[0]!.querySelector('[data-part="ship.run.fold"]')?.textContent).toContain('2 jobs passed');
  // the failed step reads beside its job; a failed run offers Re-run failed, a running one Cancel and the Wake switch
  expect(cards[1]!.textContent).toContain('upload · wrangler deploy');
  expect(cards[1]!.querySelector('[data-part="ship.run.rerun"]')).not.toBeNull();
  expect(cards[1]!.querySelector('[data-part="ship.run.wake"]')).toBeNull();
  expect(cards[0]!.querySelector('[data-part="ship.run.cancel"]')?.textContent).toBe('Cancel run');
  expect(cards[0]!.querySelector('[data-part="ship.run.wake"]')?.textContent).toContain('when this run ends');
  // a desktop draws the phone's line too, under its own part: ship.css shows it only while the pane is narrow
  expect(host.querySelector('[data-part="ship.runDock"]')).toBeNull();
  expect(host.querySelector('[data-part="ship.runDock.narrow"]')).not.toBeNull();
  stop();
});

test('the_wake_switch_runs_ship_run_wake_with_the_runs_ref', () => {
  const { host, ran, stop } = mount(false, [run({})]);
  (host.querySelector('[data-part="ship.run.wakeSwitch"] [role="switch"], [data-part="ship.run.wakeSwitch"][role="switch"]') as HTMLElement).click();
  expect(ran).toEqual([{ id: 'ship.run_wake', args: { key: KEY, run: 'o/r#7', wake: false } }]);
  stop();
});

test('on_a_phone_the_runs_are_one_line_of_chips_on_the_reply_box_and_no_card_sits_over_the_turns', () => {
  const failed = run({ id: 9, number: 47, workflow: 'Deploy', status: 'completed', conclusion: 'failure', attachedAt: 1 });
  const { host, stop } = mount(true, [run({}), failed]);
  expect(host.querySelector('[data-part="ship.runs"]')).toBeNull();
  // pick B (2026-12-12): a chip per run, the failed one first, in its tone; the whole line is one tap target
  const chips = [...host.querySelectorAll('[data-part="ship.runDock.chip"]')];
  expect(chips.map((c) => c.textContent)).toEqual(['Deploy', 'Release']);
  expect(chips.map((c) => c.getAttribute('data-tone'))).toEqual(['bad', 'warn']);
  expect(host.querySelector('[data-part="ship.runDock.hit"]')?.getAttribute('aria-label')).toBe('2 runs');
  stop();
});
