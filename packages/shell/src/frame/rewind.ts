// Edit from here (ADR-0253): the conversation back to just before a message you sent. The dialog (Rewind.tsx) asks; the
// open task's reply box takes what came back (task-reply.ts).
import { createSignal } from 'solid-js';
import { defineCommand } from '@wisp/client';
import type { Attachment } from './commands.ts';

const bare = (key: string): string => key.slice(key.indexOf(':') + 1);

export const REWIND_SETTING = 'runtime.rewind';

export interface RewindPreview {
  readonly messages: number;
  readonly agent: string;
  readonly how: 'native' | 'told' | 'fresh';
  readonly running: boolean;
  readonly helpers: readonly string[];
  readonly queued: number;
  readonly files?: { readonly files: readonly string[]; readonly commits: number } | null;
  readonly noFiles?: string | null;
}

export const rewindPreview = defineCommand<{ id: string; turn: string }, RewindPreview>({
  id: 'runtime.rewindPreview',
  owner: (a) => a.id,
  wire: (a) => ({ id: bare(a.id), turnId: a.turn }),
  optimistic: 'none',
  pending: 'the dialog, saying it looks',
});

export const rewind = defineCommand<{ id: string; turn: string; files: boolean; stop: boolean }, { text: string; attachments: readonly Attachment[] }>({
  id: 'runtime.rewind',
  owner: (a) => a.id,
  wire: (a) => ({ id: bare(a.id), turnId: a.turn, files: a.files, stop: a.stop }),
  optimistic: 'none',
  pending: 'the dialog’s button',
});

export const rewindUndo = defineCommand<{ id: string }, { messages: number; kept: boolean }>({
  id: 'runtime.rewindUndo',
  owner: (a) => a.id,
  wire: (a) => ({ id: bare(a.id) }),
  optimistic: 'none',
  pending: 'Bring them back',
});

/** What a task's reply box gets back: its message's words and what went with it. `undone`: the messages are in the
 *  conversation again, so a box still as it was filled empties. */
export interface WentBack {
  readonly key: string;
  readonly undone?: true;
  readonly text: string;
  readonly attachments: readonly Attachment[];
}
export const [wentBack, setWentBack] = createSignal<WentBack | undefined>();

/** What came back, over what was being written. */
export const over = (back: string, had: string): string => (had.trim() ? `${back}\n\n${had.trim()}` : back);
