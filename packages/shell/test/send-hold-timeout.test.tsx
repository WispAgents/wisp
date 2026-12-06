// Send waits for the send holds' checks (Ask near the limit: budget.ask) before it goes. A check whose peer isn't
// connected waits for its next welcome, so Send spun for good; it now goes after a few seconds, and the server's own
// guard (the `budget_hold` refusal) still asks.
import { afterEach, expect, test, vi } from 'vitest';
import { createClient, peerId, type Transport } from '@wisp/client';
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

// ADR-0177: Send answers within one frame. A check measured at 2–5.5 s on a cloud box held New task open with only a
// spinner; the last answer (no hold) is now used at once and asked again behind it.
test('a_send_hold_check_answered_before_answers_the_next_send_at_once', async () => {
  vi.useFakeTimers();
  const { shell, done } = setup();
  const holds = shell.context.sendHolds;
  let calls = 0;
  holds?.provide('slow', () => (calls++, new Promise((r) => setTimeout(() => r(undefined), 2_500))));
  holds?.warm?.({ peer: 'local', agent: 'claude' });
  await vi.advanceTimersByTimeAsync(2_600);
  expect(calls).toBe(1);
  let got: unknown = 'waiting';
  void holds?.check({ peer: 'local', agent: 'claude' }).then((h) => (got = h));
  await vi.advanceTimersByTimeAsync(0);
  expect(got).toBeUndefined();
  expect(calls).toBe(2); // asked again behind it
  // another harness knows nothing yet: it waits for its answer
  let other: unknown = 'waiting';
  void holds?.check({ peer: 'local', agent: 'codex' }).then((h) => (other = h));
  await vi.advanceTimersByTimeAsync(0);
  expect(other).toBe('waiting');
  done();
});

test('a_known_hold_is_asked_again_not_shown_from_memory', async () => {
  const { shell, done } = setup();
  const holds = shell.context.sendHolds;
  let near = true;
  holds?.provide('budget_hold', async () => (near ? { reason: 'budget_hold', say: 'near the limit' } : undefined));
  await expect(holds?.check({ peer: 'local', agent: 'claude' })).resolves.toEqual({ reason: 'budget_hold', say: 'near the limit' });
  near = false; // Start anyway moved the line up
  await expect(holds?.check({ peer: 'local', agent: 'claude' })).resolves.toBeUndefined();
  done();
});

test('a_check_that_timed_out_is_not_kept_as_no_hold', async () => {
  vi.useFakeTimers();
  const { shell, done } = setup();
  const holds = shell.context.sendHolds;
  holds?.provide('never', () => new Promise(() => {}));
  void holds?.check({ peer: 'local', agent: 'claude' });
  await vi.advanceTimersByTimeAsync(3_500);
  let got: unknown = 'waiting';
  void holds?.check({ peer: 'local', agent: 'claude' }).then((h) => (got = h));
  await vi.advanceTimersByTimeAsync(0);
  expect(got).toBe('waiting');
  done();
});

// IOS-25: New task's Send while its computer is known to be offline spun 3 s on the check (HOLD_CHECK_MS) before the
// task page opened. A computer that's away can't answer: the send goes at once (the outbox keeps it), and the server's
// guard asks once it arrives.
test('a_send_hold_check_for_a_computer_that_is_away_answers_at_once_without_asking', async () => {
  const home = peerId('local');
  const client = createClient({ clientId: 'c1', build: 't', home, width: 1280 });
  // the computer's link is down
  const down: Transport = {
    kind: 'http',
    // eslint-disable-next-line require-yield
    connect: async function* () {
      throw new Error('Load failed');
    },
    post: () => Promise.reject(new Error('Load failed')),
  };
  await client.start([{ peer: home, name: 'box', transport: down }]);
  await vi.waitFor(() => expect(client.peers.status(home)().kind).toBe('unreachable'));
  const shell = createShell({ client, toaster: createToaster(), platform: nullPlatform(), home, window: window as unknown as ShellWindow });
  let calls = 0;
  shell.context.sendHolds?.provide('never', () => (calls++, new Promise(() => {})));
  let got: unknown = 'waiting';
  void shell.context.sendHolds?.check({ peer: 'local', agent: 'claude' }).then((h) => (got = h));
  await Promise.resolve();
  await Promise.resolve();
  expect(got).toBeUndefined();
  expect(calls).toBe(0);
  shell.dispose();
  client.dispose();
});
