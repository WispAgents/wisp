// Whose a sandbox is, in words. Its strings are lazy (en.lazy.json): only Settings → Sandboxes says them, so they and
// this load with it, not with the first screen (ADR-0011).
import './i18n/lazy.ts';
import type { Say } from './model.ts';

/** Whose it is, in words: a task's, a delegate's, a crew job's or member's own, a goal's judges'. */
export function ownerWords(owner: unknown, say: Say, name: (crewId: string) => string = (c) => c): string {
  const o = (owner ?? {}) as Record<string, unknown>;
  if (typeof o['task'] === 'string') return say('sandbox.owner.task');
  if (typeof o['pending'] === 'number') return say('sandbox.owner.pending');
  if (typeof o['lead'] === 'string') return say('sandbox.owner.delegate', { member: String(o['member'] ?? '') });
  if (typeof o['crew'] === 'string' && typeof o['job'] === 'string') return say('sandbox.owner.job', { name: name(o['crew'] as string) });
  if (typeof o['crew'] === 'string') return say('sandbox.owner.member', { name: name(o['crew'] as string) });
  if (typeof o['judges'] === 'string') return say('sandbox.owner.judges');
  return say('sandbox.owner.none');
}
