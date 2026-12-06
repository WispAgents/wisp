// A sent prompt with its mentions as v1's chips (mention-text.js mentionHtml, composer.css a.mn): `@Title`, a button that
// opens the task (crew member, My Stuff) it names. Loaded by links.tsx's LinkedText only for a prompt that has one.
import type { JSX } from 'solid-js';
import '../../css/mention.css';
import { textRuns, useLinkRenderer } from './links.tsx';
import type { LinkedTextProps, MentionRef } from './mention-types.ts';

// the runtime's own rule (runtime/core prompt/mentions.rs): a title with no ] or newline, an id of 6-40 [a-z0-9]
const MENTION_RE = /@\[([^\]\n]{1,200})\]\((wisp|crew|stuff):([a-z0-9]{6,40})\)/g;

/** A prompt in runs: its mentions (drawn as `@Title`), and the rest as text and bare URLs (textRuns). Pure. */
export function promptRuns(s: string): readonly { readonly url?: true; readonly mention?: MentionRef; readonly v: string }[] {
  const out: { url?: true; mention?: MentionRef; v: string }[] = [];
  let at = 0;
  for (const m of s.matchAll(MENTION_RE)) {
    const [, title = '', scheme = '', id = ''] = m;
    if (m.index > at) out.push(...textRuns(s.slice(at, m.index)));
    out.push({ mention: { kind: scheme === 'wisp' ? 'task' : (scheme as 'crew' | 'stuff'), id, title }, v: `@${title}` });
    at = m.index + m[0].length;
  }
  if (at < s.length) out.push(...textRuns(s.slice(at)));
  return out;
}

export function MentionText(props: LinkedTextProps): JSX.Element {
  const render = useLinkRenderer();
  const chip = (m: MentionRef, v: string): JSX.Element => {
    const open = props.onMention;
    if (!open) return <span data-kit="mention" data-mention={m.kind}>{v}</span>;
    return (
      <button type="button" data-kit="mention" data-mention={m.kind} title={props.mentionTip?.(m)} onClick={() => open(m)}>
        {v}
      </button>
    );
  };
  return <>{() => promptRuns(props.text).map((r) => (r.mention ? chip(r.mention, r.v) : r.url && render ? render(r.v, () => r.v) : r.v))}</>;
}
