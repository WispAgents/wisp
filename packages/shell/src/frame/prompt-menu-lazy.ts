// A prompt box's @ and / menus, loaded after the first screen (ADR-0216, ADR-0213's named cut): the box gets this
// stand-in at once and the real menu (prompt-menu.ts) once the first screen is up or the box is typed in, made under the box's own owner so
// it's freed with it. Until then nothing opens a menu, a paste is the browser's, and what is sent, reset or put back
// still carries the draft's mentions (mentions.ts), so a send in that moment loses none.
import { createSignal, getOwner, runWithOwner } from 'solid-js';
import { afterFirstScreen } from '@wisp/ui/pure';
import type { Json } from '@wisp/client';
import { asMentions, decodeMentions, encodeMentions, type Mentioned } from './mentions.ts';
import type { PromptMenu, usePromptMenu as UseReal } from './prompt-menu.ts';

type Options = Parameters<typeof UseReal>[0];

let loading: Promise<typeof import('./prompt-menu.ts')> | undefined;
/** The menus' chunk, fetched once. */
export const loadPromptMenu = (): Promise<typeof import('./prompt-menu.ts')> => (loading ??= import('./prompt-menu.ts'));

export function usePromptMenu(o: Options): PromptMenu {
  const owner = getOwner();
  const [real, setReal] = createSignal<PromptMenu>();
  // a box without a draft keeps its mentions in the real menu only; one that's put back before it's here keeps them here
  let early: readonly Mentioned[] = [];
  const draftKey = o.draft && ([o.draft[0], `${o.draft[1]}.mentions`] as const);
  const draft = draftKey && o.shell.client.drafts.get<Json>(draftKey[0], draftKey[1]);
  const kept = (): readonly Mentioned[] => (draft ? asMentions(draft()) : early);
  const keep = (ms: readonly Mentioned[]): void => {
    if (draftKey) o.shell.client.drafts.set(draftKey[0], draftKey[1], ms.length > 0 ? (ms as unknown as Json) : undefined);
    else early = ms;
  };
  let asked = false;
  const bind = (): void => {
    if (asked) return;
    asked = true;
    void loadPromptMenu().then((m) =>
      runWithOwner(owner, () => {
        const menu = m.usePromptMenu(o);
        // what was put back meanwhile, for a box whose mentions aren't in a draft
        if (!draftKey && early.length > 0) menu.restore(encodeMentions(o.text(), early));
        setReal(menu);
      }),
    );
  };
  // once the first screen is up (never in the budget gate's run), or as soon as someone types
  afterFirstScreen(bind);
  return {
    suggest: () => real()?.suggest(),
    typed: (text, e) => {
      const r = real();
      if (r) return r.typed(text, e);
      bind();
      return text;
    },
    encode: (text) => real()?.encode(text) ?? encodeMentions(text, kept()),
    reset: () => {
      const r = real();
      if (r) r.reset();
      else keep([]);
    },
    restore: (stored) => {
      const r = real();
      if (r) return r.restore(stored);
      const back = decodeMentions(stored);
      keep([...kept().filter((x) => !back.mentions.some((g) => g.title === x.title)), ...back.mentions]);
      o.setText(back.text);
      return back.text;
    },
    paste: (e) => real()?.paste(e) ?? false,
  };
}
