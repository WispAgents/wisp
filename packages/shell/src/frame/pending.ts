// What plugins send with a task's next follow-up (PromptSourceDef.pending: comments on lines, Design mode's notes),
// all of them: each source gets the follow-up as the one before left it, their files go together, and a send that
// went (or was refused) tells each one. Pure: the reply box's Send (reply-send.ts) runs it.
import type { PendingPrompt } from '../contract.ts';

/** Every source's part of the follow-up, in order; undefined when none has anything waiting. */
export function mergePending(parts: readonly ((text: string) => PendingPrompt | undefined)[], text: string): PendingPrompt | undefined {
  const took: PendingPrompt[] = [];
  let now = text;
  for (const part of parts) {
    const p = part(now);
    if (!p) continue;
    took.push(p);
    now = p.text;
  }
  if (took.length === 0) return undefined;
  const files = took.flatMap((p) => p.files ?? []);
  return {
    text: now,
    ...(files.length > 0 && { files }),
    taken: () => took.forEach((p) => p.taken()),
    back: () => took.forEach((p) => p.back()),
  };
}
