import { expect, test, vi } from 'vitest';
import { CommandError } from '@wisp/client';
import type { ShellContext } from '@wisp/shell/contract';
import { onHoldRefusal } from '../src/hold-toast.ts';

function fakeShell(knownReasons: readonly string[]) {
  const calls: { message: string; action?: { label: string; onClick: () => void } }[] = [];
  const shell = {
    t: (k: string) => (k === 'shell-task.hold.send' ? 'Send anyway' : k),
    sendHolds: {
      answers: (reason: string | undefined) => (reason && knownReasons.includes(reason) ? () => Promise.resolve(undefined) : undefined),
    },
    toast: {
      error: (message: string, opts?: { action?: { label: string; onClick: () => void } }) => {
        calls.push({ message, ...(opts?.action && { action: opts.action }) });
      },
    },
  } as unknown as ShellContext;
  return { shell, calls };
}

test('on_hold_refusal_toasts_with_send_anyway_for_budget_hold', () => {
  const { shell, calls } = fakeShell(['budget_hold']);
  const retry = vi.fn();
  const err = new CommandError({ code: 'vetoed', reason: 'budget_hold', message: 'Claude Code weekly window is at 95%.' });
  onHoldRefusal(shell, err, retry);
  expect(calls).toHaveLength(1);
  expect(calls[0]?.message).toBe('Claude Code weekly window is at 95%.');
  expect(calls[0]?.action?.label).toBe('Send anyway');
  calls[0]?.action?.onClick();
  expect(retry).toHaveBeenCalledTimes(1);
});

test('on_hold_refusal_ignores_non_hold_errors_already_toasted_by_shell', () => {
  const { shell, calls } = fakeShell(['budget_hold']);
  const retry = vi.fn();
  onHoldRefusal(shell, new CommandError({ code: 'unavailable', message: 'offline' }), retry);
  expect(calls).toHaveLength(0);
  expect(retry).not.toHaveBeenCalled();
});
