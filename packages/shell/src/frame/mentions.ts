// A prompt box's mentions as they are sent (`@[Title](scheme:id)`, v1 mention-text.js) and read back: pure, and on the
// first screen so a box encodes what it sends before its @ and / menus (prompt-menu.ts, loaded after it) are here
// (ADR-0216).
import type { Json } from '@wisp/client';

export interface Mentioned {
  readonly scheme: 'wisp' | 'crew' | 'stuff';
  readonly id: string;
  readonly title: string;
}

/** v1's stored form of one mention, `@[Title](scheme:id)`: a title without `]` or a line break, an id without `)` or a space */
const STORED = /@\[([^\]\n]+)\]\((wisp|crew|stuff):([^)\s]+)\)/g;
/** what may follow a whole `@Title` besides a space or the end: a sentence's punctuation (never a letter, digit, `-` or
 *  `'`: `@Authentic` and `@Auth-bug` are other words than `@Auth`) */
const ENDS = /[.,;:!?)\]}"]/;
const spansOf = (text: string): (readonly [number, number])[] => [...text.matchAll(STORED)].map((m) => [m.index, m.index + m[0].length] as const);

/**
 * What is sent: each picked `@Title` still in the text as `@[Title](scheme:id)` (v1's stored form); the rest as typed.
 * A `@Title` counts only as a whole word, where menuAt opens (the start or after a space) up to the end, a space or
 * punctuation, every time it's there; the longest title first and what is already stored left as it is, so picking
 * `Auth` and `Auth bug` never sends `@[Auth](…) bug` nor reads `@Auth` inside `@[Auth bug](…)` (doc25b).
 */
export function encodeMentions(text: string, mentions: readonly Mentioned[]): string {
  let out = text;
  for (const m of [...mentions].sort((a, b) => b.title.length - a.title.length)) {
    if (!m.title) continue;
    const shown = `@${m.title}`;
    const stored = spansOf(out);
    let next = '';
    let from = 0;
    for (let i = out.indexOf(shown); i >= 0; i = out.indexOf(shown, i + 1)) {
      const at = i;
      const end = at + shown.length;
      if (at < from || stored.some(([a, b]) => at >= a && at < b)) continue;
      if (at > 0 && !/\s/.test(out[at - 1] ?? '')) continue;
      if (end < out.length && !/\s/.test(out[end] ?? '') && !ENDS.test(out[end] ?? '')) continue;
      next += `${out.slice(from, at)}@[${m.title}](${m.scheme}:${m.id})`;
      from = end;
    }
    out = next + out.slice(from);
  }
  return out;
}

/**
 * The box's form of sent text (doc25a): each `@[Title](scheme:id)` back to the `@Title` the box shows, with its mention
 * (in order, once each), so a prompt put back (↑'s history, a refused send) sends its mentions again. Anything else,
 * half-written markup included, stays as it is. `decodeMentions(encodeMentions(t, ms))` gives back `t` and `ms`.
 */
export function decodeMentions(text: string): { text: string; mentions: Mentioned[] } {
  const mentions: Mentioned[] = [];
  const out = text.replace(STORED, (_, title: string, scheme: Mentioned['scheme'], id: string) => {
    if (!mentions.some((m) => m.scheme === scheme && m.id === id && m.title === title)) mentions.push({ scheme, id, title });
    return `@${title}`;
  });
  return { text: out, mentions };
}

/** Mentions kept in a draft (persisted: read as data, anything else dropped) */
export const asMentions = (v: Json | undefined): readonly Mentioned[] =>
  Array.isArray(v)
    ? (v as unknown[]).filter((m): m is Mentioned => {
        const x = m as Partial<Mentioned> | null;
        return !!x && typeof x.id === 'string' && typeof x.title === 'string' && (x.scheme === 'wisp' || x.scheme === 'crew' || x.scheme === 'stuff');
      })
    : [];
