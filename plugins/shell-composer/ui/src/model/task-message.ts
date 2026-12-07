// A follow-up another task sent (ADR-0184) is queued `by: "task:<sender id>"`.

/** The sending task's id, when `by` is a task's message. */
export function taskSender(by: unknown): string | undefined {
  if (typeof by !== 'string' || !by.startsWith('task:')) return undefined;
  const id = by.slice('task:'.length);
  return id === '' ? undefined : id;
}
