// The @ and / menus of a prompt box (v1 composer.js mention and slash menus): what the host offers for what's typed
// after the trigger, at the caret's line: over it (the reply box) or under it (New task), flipped to stay on screen, ↑/↓ to move, ↵ or Tab to pick, Esc to close.
// The host owns the list and what a pick does; the kit draws it and routes the keys.
import { createEffect, onCleanup, onMount, Show, type JSX } from 'solid-js';
import { SuggestList } from './SuggestList.tsx';
import type { PromptSuggest } from './suggest-keys.ts';

export function PromptSuggestList(props: { readonly suggest: PromptSuggest | undefined; readonly place: 'above' | 'below' }): JSX.Element {
  return (
    <Show when={props.suggest && props.suggest.items.length > 0 && props.suggest}>
      {(s) => {
        let el!: HTMLDivElement;
        // at the caret's line, inside what's seen (suggest-place.ts, loaded with the first menu, off the first screen;
        // hidden until placed): again on each keystroke (a new suggest), a scroll of the box, and a resize of the window
        // or the visual viewport (a phone's keyboard coming up)
        const box = (): HTMLTextAreaElement | null | undefined => el.offsetParent?.querySelector('textarea');
        const place = (): void =>
          void import('./suggest-place.ts').then(({ caretBox, placeSuggest, seenBox }) => {
            const t = box();
            if (!t) return;
            const p = placeSuggest({ caret: caretBox(t, t.selectionEnd), parent: el.offsetParent!.getBoundingClientRect(), view: seenBox(el), width: el.offsetWidth, want: props.place });
            el.style.cssText = `left:${p.x}px;top:${p.y}px;--ps-max:${p.max}px${p.dir === 'up' ? ';translate:0 -100%' : ''}`;
          });
        createEffect(() => (s(), place()));
        onMount(() => {
          const v = window.visualViewport;
          const on = [box(), window, v, v];
          on.forEach((t, i) => t?.addEventListener(i % 3 ? 'resize' : 'scroll', place));
          onCleanup(() => on.forEach((t, i) => t?.removeEventListener(i % 3 ? 'resize' : 'scroll', place)));
        });
        return (
          <div data-kit="prompt-suggest" ref={el} style={{ visibility: 'hidden' }}>
            <SuggestList id={s().id} aria-label={s().label} items={s().items} active={s().active} onPick={s().onPick} onActive={s().onActive} part="composer.suggest" />
          </div>
        );
      }}
    </Show>
  );
}

/** A prompt box as a drop target for files (v1 attachments.js): it lights up while files are over it; text drops
 * stay the browser's (into the box). Returns the box's handlers; none when the host takes no files. */
export function dropHandlers(
  onFiles: () => ((files: File[]) => void) | undefined,
  setOver: (on: boolean) => void,
): {
  onDragOver?: (e: DragEvent) => void;
  onDragLeave?: (e: DragEvent) => void;
  onDrop?: (e: DragEvent) => void;
} {
  const hasFiles = (e: DragEvent): boolean => [...(e.dataTransfer?.types ?? [])].includes('Files');
  return {
    onDragOver: (e) => {
      if (!onFiles() || !hasFiles(e)) return;
      e.preventDefault();
      setOver(true);
    },
    onDragLeave: (e) => {
      if (!(e.currentTarget as Element).contains(e.relatedTarget as Node | null)) setOver(false);
    },
    onDrop: (e) => {
      const take = onFiles();
      setOver(false);
      if (!take || !hasFiles(e)) return;
      e.preventDefault();
      const files = [...(e.dataTransfer?.files ?? [])];
      if (files.length) take(files);
    },
  };
}
