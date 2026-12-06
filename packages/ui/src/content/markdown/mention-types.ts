// The shapes of a sent prompt's mentions (mention-text.tsx draws them; links.tsx's LinkedText takes these props).

/** A mention in a sent prompt (v1 mention-text.js): `@[Title](wisp:<id>)` a task, `crew:` a crew member, `stuff:` My Stuff. */
export interface MentionRef {
  readonly kind: 'task' | 'crew' | 'stuff';
  readonly id: string;
  readonly title: string;
}

export interface LinkedTextProps {
  readonly text: string;
  /** a mention clicked: open what it names. None: inert chips */
  readonly onMention?: ((m: MentionRef) => void) | undefined;
  /** a chip's tooltip */
  readonly mentionTip?: ((m: MentionRef) => string) | undefined;
}
