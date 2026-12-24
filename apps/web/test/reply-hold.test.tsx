// @vitest-environment happy-dom
// Clicking an answer suggestion (`next` ⌘-click, `actions` reply, `question` option on a finished task) when the
// agent's usage limit has passed must show the reply box's HoldRow ("Send anyway" / "Wait until …") instead of
// failing silently with no feedback.
import { afterEach, expect, test } from 'vitest';
import { CommandError, createClient, peerId, type EntityKey } from '@wisp/client';
import { createShell, nullPlatform, type PlatformKind, type ShellWindow } from '@wisp/shell';
import { createToaster } from '@wisp/ui';
import { createMockPeer } from '../dev/mock-peer.ts';
import { memTransport } from '../dev/mem-transport.ts';
import { pluginUis } from '../src/plugins.ts';
import { hop, until } from './until.ts';

let stops: (() => void)[] = [];
afterEach(() => {
  for (const s of stops) s();
  stops = [];
  (document.activeElement as HTMLElement | null)?.blur?.();
  document.body.innerHTML = '';
});

interface Opts {
  readonly kind?: PlatformKind;
  /** pre-send check returns a hold (normal path) */
  readonly preHold?: boolean;
  /** pre-send check returns no hold, but server vetoes `runtime.followUp` with `budget_hold` (ADR-0177 backstop path) */
  readonly serverHold?: boolean;
  /** extra blocks appended to the opened task's latest turn */
  readonly extraBlocks?: readonly Record<string, unknown>[];
}

async function openFinishedTask(o: Opts = {}) {
  const mock = createMockPeer({ epoch: 'e1' });
  const home = peerId('local');
  const kind = o.kind ?? 'browser';
  const width = kind === 'ios' || kind === 'android' ? 390 : 1440;
  const client = createClient({ clientId: 'c1', build: 't', home, width });
  const toaster = createToaster();
  const shell = createShell({ client, toaster, platform: nullPlatform({ kind }), home, window: window as unknown as ShellWindow });
  for (const { def } of pluginUis()) if (def) shell.register(def);
  const untilReset = Date.now() + 3_600_000;
  if (o.preHold !== false || o.serverHold) {
    mock.handle('budget.ask', () => ({
      ops: [],
      result: {
        agent: 'claude',
        account: 'default',
        window: 'seven_day',
        label: 'Weekly',
        used: 0.91,
        line: 0.9,
        to: [0.91, 0.912],
        resetsAt: untilReset,
        why: 'Weekly usage window is at 91%, past your 90% line.',
      },
    }));
    if (o.serverHold) {
      // simulate ADR-0177 stale cache: pre-check passes once, server vetoes with `budget_hold`, then `answers('budget_hold')` asks `budget.ask`
      shell.context.sendHolds!.check = () => Promise.resolve(undefined);
    }
  }
  const sent: { id: string; args: Record<string, unknown> }[] = [];
  const run = client.commands.run.bind(client.commands);
  client.commands.run = ((cmd: { id: string }, args: Record<string, unknown>) => {
    sent.push({ id: cmd.id, args });
    if (o.serverHold && cmd.id === 'runtime.followUp' && args['confirmLimit'] !== true) {
      return Promise.reject(new CommandError({ code: 'vetoed', reason: 'budget_hold', message: 'Claude Code’s weekly window is at 91%.' }));
    }
    return run(cmd as never, args as never);
  }) as typeof client.commands.run;
  if (o.extraBlocks?.length) {
    const sess = mock.rows('list').find((r) => (r.v as { state?: string }).state === 'review');
    expect(sess).toBeDefined();
    const bare = sess!.id.slice(sess!.id.indexOf(':') + 1);
    const turns = mock.rows(`session:${bare}`).filter((r) => r.e === 'turn');
    const turn = turns.reduce((a, b) => ((b.v as { idx?: number }).idx ?? 0) >= ((a.v as { idx?: number }).idx ?? 0) ? b : a);
    const body = (turn.v as { body: { presentation: { blocks: Record<string, unknown>[] } } }).body;
    body.presentation = { ...body.presentation, blocks: [...body.presentation.blocks, ...o.extraBlocks] };
  }
  await client.start([{ peer: home, name: 'mock', transport: memTransport(mock) }]);
  const root = document.createElement('div');
  document.body.append(root);
  const stop = shell.render(root);
  stops.push(() => {
    stop();
    shell.dispose();
  });
  await until(() => client.entities.keys('session')().length > 0);
  const task = client.entities.list<{ id: string; state: string }>('session')().find((r) => r.state === 'review');
  expect(task).toBeDefined();
  client.nav.navigate({ t: 'openTask', id: task!.id as EntityKey as never });
  await until(() => root.querySelector('[data-part="composer.input"]') !== null && root.querySelector('[data-part="block.actions.go"]') !== null);
  const box = root.querySelector<HTMLTextAreaElement>('[data-part="composer.input"]')!;
  const holdRow = (): HTMLElement | null => root.querySelector('[data-part="composer.hold"]');
  const sendAnyway = (): HTMLButtonElement | null => root.querySelector('[data-part="composer.hold.go"]');
  const waitBtn = (): HTMLButtonElement | null => root.querySelector('[data-part="composer.hold.wait"]');
  return { root, sent, box, holdRow, sendAnyway, waitBtn };
}

test('clicking_an_action_reply_near_the_limit_shows_hold_row_and_send_anyway_sends_it', async () => {
  const { root, sent, box, holdRow, sendAnyway } = await openFinishedTask({ preHold: true });
  const go = root.querySelector<HTMLButtonElement>('[data-part="block.actions.go"]')!;
  go.click();
  await until(() => holdRow() !== null);
  expect(holdRow()?.textContent).toContain('91%');
  expect(sendAnyway()?.textContent).toContain('Send anyway');
  expect(box.value).toBe('Commit this and open a PR');
  expect(sent.filter((c) => c.id === 'runtime.followUp')).toHaveLength(0);
  // the action button reverts from Sent so it isn't stuck disabled if the user cancels
  await until(() => go.disabled === false);
  expect(go.getAttribute('aria-label')).toBeNull();
  // Send anyway sends the follow-up with confirmLimit: true
  sendAnyway()!.click();
  await until(() => sent.some((c) => c.id === 'runtime.followUp'));
  const follow = sent.find((c) => c.id === 'runtime.followUp');
  expect(follow?.args['text']).toBe('Commit this and open a PR');
  expect(follow?.args['confirmLimit']).toBe(true);
});

test('cmd_clicking_a_next_suggestion_near_the_limit_shows_hold_row_and_wait_until_schedules_it', async () => {
  const { root, sent, box, holdRow, waitBtn } = await openFinishedTask({
    preHold: true,
    extraBlocks: [{ type: 'next', items: ['Add a regression test'] }],
  });
  await until(() => root.querySelector('[data-part="block.next.chip"]') !== null);
  const chip = root.querySelector<HTMLButtonElement>('[data-part="block.next.chip"]')!;
  chip.dispatchEvent(new MouseEvent('click', { bubbles: true, metaKey: true }));
  await until(() => holdRow() !== null && waitBtn() !== null);
  expect(box.value).toBe('Add a regression test');
  expect(sent.filter((c) => c.id === 'runtime.followUp')).toHaveLength(0);
  waitBtn()!.click();
  await until(() => sent.some((c) => c.id === 'later.add'));
  await hop();
  expect(sent.filter((c) => c.id === 'runtime.followUp')).toHaveLength(0);
});

test('server_budget_hold_veto_on_a_question_option_shows_hold_row_and_send_anyway_succeeds', async () => {
  const { root, sent, box, holdRow, sendAnyway } = await openFinishedTask({
    preHold: false,
    serverHold: true,
    extraBlocks: [{ type: 'question', question: 'Next step?', options: [{ label: 'Ship now', reply: 'Ship it now' }] }],
  });
  await until(() => root.querySelector('[data-part="block.question.option"]') !== null);
  const opt = root.querySelector<HTMLButtonElement>('[data-part="block.question.option"]')!;
  expect(opt.disabled).toBe(false);
  opt.click();
  await until(() => holdRow() !== null);
  expect(holdRow()?.textContent).toContain('91%');
  expect(box.value).toBe('Ship it now');
  sendAnyway()!.click();
  await until(() => sent.some((c) => c.id === 'runtime.followUp' && c.args['confirmLimit'] === true));
  const confirmed = sent.find((c) => c.id === 'runtime.followUp' && c.args['confirmLimit'] === true);
  expect(confirmed?.args['text']).toBe('Ship it now');
});

test('holding_a_clicked_suggestion_keeps_an_existing_draft_in_the_reply_box', async () => {
  const { root, sent, box, holdRow, sendAnyway } = await openFinishedTask({ preHold: true });
  box.value = 'my unsent notes';
  box.dispatchEvent(new InputEvent('input', { bubbles: true }));
  await until(() => box.value === 'my unsent notes');
  root.querySelector<HTMLButtonElement>('[data-part="block.actions.go"]')!.click();
  await until(() => holdRow() !== null);
  expect(box.value, 'existing draft is preserved').toBe('my unsent notes');
  sendAnyway()!.click();
  await until(() => sent.some((c) => c.id === 'runtime.followUp'));
  const follow = sent.find((c) => c.id === 'runtime.followUp');
  expect(follow?.args['text']).toBe('Commit this and open a PR');
  expect(follow?.args['confirmLimit']).toBe(true);
  expect(box.value, 'existing draft stays after sending the clicked reply').toBe('my unsent notes');
});

test.each(['ios', 'android'] as const)('phone_%s_shows_hold_row_and_send_anyway_on_clicked_suggestion', async (kind) => {
  const { root, sent, holdRow, sendAnyway } = await openFinishedTask({ kind, preHold: true });
  root.querySelector<HTMLButtonElement>('[data-part="block.actions.go"]')!.click();
  await until(() => holdRow() !== null);
  expect(sendAnyway()?.textContent).toContain('Send anyway');
  sendAnyway()!.click();
  await until(() => sent.some((c) => c.id === 'runtime.followUp' && c.args['confirmLimit'] === true));
});
