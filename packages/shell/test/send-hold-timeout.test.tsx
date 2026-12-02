// Send waits for the send holds' checks (Ask near the limit: budget.ask) before it goes. A check whose peer isn't
// connected waits for its next welcome, so Send spun for good; it now goes after a few seconds, and the server's own
// guard (the `budget_hold` refusal) still asks.
import { afterEach, expect, test, vi } from 'vitest';
import { createClient, peerId } from '@wisp/client';
import { createToaster } from '@wisp/ui';
import { createShell, type ShellWindow } from '../src/shell.tsx';
import { nullPlatform } from '../src/platform/index.ts';

afterEach(() => void vi.useRealTimers());

function setup() {
  const home = peerId('local');
  const client = createClient({ clientId: 'c1', build: 't', home, width: 1280 });
  const shell = createShell({ client, toaster: createToaster(), platform: nullPlatform(), home, window: window as unknown as ShellWindow });
  return { shell, done: () => (shell.dispose(), client.dispose()) };
}

test('a_send_hold_check_that_never_answers_lets_the_send_go', async () => {
  vi.useFakeTimers();
  const { shell, done } = setup();
  const holds = shell.context.sendHolds;
  holds?.provide('never', () => new Promise(() => {}));
  let got: unknown = 'waiting';
  void holds?.check({ peer: 'local', agent: 'claude' }).then((h) => (got = h));
  await vi.advanceTimersByTimeAsync(2_000);
  expect(got).toBe('waiting');
  await vi.advanceTimersByTimeAsync(1_500);
  expect(got).toBeUndefined();
  done();
});

test('a_send_hold_check_that_answers_still_holds', async () => {
  const { shell, done } = setup();
  const holds = shell.context.sendHolds;
  holds?.provide('budget_hold', async () => ({ reason: 'budget_hold', say: 'near the limit' }));
  await expect(holds?.check({ peer: 'local', agent: 'claude' })).resolves.toEqual({ reason: 'budget_hold', say: 'near the limit' });
  done();
});
