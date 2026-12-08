// A follow-up sent outside the reply box (Retry, Send comments, Continue on…) that the server refused with a hold
// reason (e.g. `budget_hold`): `toasts.ts` suppresses the default error toast expecting a HoldRow in a composer, so
// show the refusal here with a "Send anyway" button that re-sends with `confirmLimit: true`.
import type { ShellContext } from '@wisp/shell/contract';
import './i18n/lazy.ts';

export function onHoldRefusal(shell: ShellContext, err: unknown, sendAnyway: () => void): void {
  const reason = (err as { reason?: string } | null)?.reason;
  if (!shell.sendHolds?.answers(reason)) return;
  const message = err instanceof Error && err.message.trim() ? err.message.trim() : reason ?? '';
  if (!message) return;
  shell.toast.error(message, { action: { label: shell.t('shell-task.hold.send'), onClick: sendAnyway } });
}
