// The notes going out: with the reply box's next follow-up (the prompt source's `pending`), or alone (Send notes on
// the stage and on the tray over the reply box). Either way the drafts are numbered as the page shows them, each with
// its screenshot as an attachment, and once they went they're marked sent with the task's turn count then, so they
// turn done when the agent has answered (model.ts stateOf).
import { entityKey, newRowId, type EntityKey, type PeerId, type PluginClient } from '@wisp/client';
import type { PendingPrompt } from '@wisp/shell/contract';
import { followUp } from './commands.ts';
import { shotsOf, withNotes, type NotesFor, type Pin } from './model.ts';
import { pinsOf } from './pins.ts';
import { peerOf, taskView } from './row.ts';

const sessionOf = (client: PluginClient, key: string) => taskView(client.entities.row<unknown>('session', key as EntityKey)());

/** What the notes say about the app they're on: its address (the first note's), a My Stuff app. */
export function notesFor(client: PluginClient, key: string, drafts: readonly Pin[]): NotesFor {
  const p = sessionOf(client, key)?.preview;
  const app = drafts.find((d) => d.app)?.app;
  return { ...(app && { app }), ...(p?.stuff && { stuff: { id: p.stuff, title: p.label ?? p.stuff } }) };
}

/** Marks the drafts sent, with the task's turn count now. */
function markSent(client: PluginClient, key: string, ids: ReadonlySet<string>): void {
  const turns = sessionOf(client, key)?.turns ?? 0;
  pinsOf(client).update(key, (cur) => cur.map((p): Pin => (ids.has(p.id) ? { ...p, state: 'sent', turns } : p)));
}

/** The reply box's prompt source: the drafts at the top of the follow-up, their screenshots as its files. */
export function pendingNotes(text: string, client: PluginClient, key: string): PendingPrompt | undefined {
  const drafts = pinsOf(client).of(key).filter((p) => p.state === 'draft');
  if (drafts.length === 0) return undefined;
  const files = shotsOf(drafts);
  const names = new Set(files.map((f) => f.name));
  return {
    text: withNotes(drafts, text, notesFor(client, key, drafts), names),
    files,
    taken: () => markSent(client, key, new Set(drafts.map((p) => p.id))),
    back: () => undefined, // they stay drafts until a send takes them
  };
}

// the tasks whose notes are on their way: a second Send (a double click, the tray and the stage at once) waits for none
const flying = new Set<string>();

/** Send notes: the drafts alone as the follow-up, their screenshots uploaded first (one that fails goes without).
 *  They show as sent at once, so the reply box can't take them again while they upload; back to drafts if refused. */
export async function sendNotes(client: PluginClient, key: EntityKey): Promise<void> {
  if (flying.has(key)) return;
  const drafts = pinsOf(client).of(key).filter((p) => p.state === 'draft');
  if (drafts.length === 0) return;
  const ids = new Set(drafts.map((p) => p.id));
  flying.add(key);
  markSent(client, key, ids);
  try {
    const peer = peerOf(key) as PeerId;
    const http = client.http(peer);
    const attachments: { id: string; name: string; mime: string; size: number }[] = [];
    for (const f of shotsOf(drafts)) {
      try {
        const u = (await http.send({ method: 'POST', path: `/uploads?name=${encodeURIComponent(f.name)}&type=${encodeURIComponent(f.type)}`, body: f, contentType: 'application/octet-stream' })) as { id: string; name: string; mime: string; size: number };
        attachments.push({ id: u.id, name: u.name, mime: u.mime, size: u.size });
      } catch {
        // the note goes without its picture; its words say no screenshot then
      }
    }
    const names = new Set(attachments.map((a) => a.name));
    const text = withNotes(drafts, '', notesFor(client, key, drafts), names);
    await client.run(followUp, { id: key, text, turnId: entityKey(peer, newRowId()) as EntityKey, idx: sessionOf(client, key)?.turns ?? 0, at: Date.now(), ...(attachments.length > 0 && { attachments }) });
  } catch (e) {
    pinsOf(client).update(key, (cur) => cur.map((p): Pin => (ids.has(p.id) ? { ...p, state: 'draft' } : p)));
    throw e;
  } finally {
    flying.delete(key);
  }
}
