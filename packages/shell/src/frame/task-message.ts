// A message another task sent (ADR-0184): its turn and queue item are sent `by: "task:<sender id>"`. The sender is
// shown by its live title, looked up by id among this computer's tasks; one that is gone reads as its short id.

const PREFIX = 'task:';

/** The sending task's id, when `by` is a task's message. */
export function taskSender(by: string | undefined): string | undefined {
  if (by === undefined || !by.startsWith(PREFIX)) return undefined;
  const id = by.slice(PREFIX.length);
  return id === '' ? undefined : id;
}

/** What the sender is called: its title, else its id's first 8 characters. */
export function senderName(id: string, title: string | undefined): string {
  const t = (title ?? '').trim();
  return t === '' ? id.slice(0, 8) : t;
}
