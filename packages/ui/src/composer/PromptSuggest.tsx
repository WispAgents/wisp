// The @ and / menus of a prompt box (v1 composer.js mention and slash menus): what the host offers for what's typed
// after the trigger, at the caret's line: over it (the reply box) or under it (New task), flipped to stay on screen, ↑/↓ to move, ↵ or Tab to pick, Esc to close.
// The host owns the list and what a pick does; the kit draws it and routes the keys.
import { createEffect, onCleanup, Show, type JSX } from 'solid-js';
import { SuggestList } from './SuggestList.tsx';
import type { PromptSuggest } from './suggest-keys.ts';
import { caretBox, placeSuggest, seenBox } from './suggest-place.ts';

export function PromptSuggestList(props: { readonly suggest: PromptSuggest | undefined; readonly place: 'above' | 'below' }): JSX.Element {
  return (
    <Show when={props.suggest && props.suggest.items.length > 0 && props.suggest}>
      {(s) => {
        let el!: HTMLDivElement;
        // at the caret's line, inside what's seen (suggest-place.ts: the screen less the keyboard and what clips the box): again on each keystroke (a new suggest), a scroll
        // of the box, and a resize of the window or the visual viewport (a phone's keyboard coming up)
        const place = (): void => {
          const parent = el.offsetParent;
          const box = parent?.querySelector('textarea');
          if (!parent || !box) return;
          const p = placeSuggest({
            caret: caretBox(box, box.selectionEnd),
            parent: parent.getBoundingClientRect(),
            view: seenBox(el),
            width: el.offsetWidth,
            want: props.place,
          });
          el.style.setProperty('--ps-x', `${p.x}px`);
          el.style.setProperty('--ps-y', `${p.y}px`);
          el.style.setProperty('--ps-max', `${p.max}px`);
          el.dataset['dir'] = p.dir;
        };
        createEffect(() => {
          s();
          place();
        });
        const on = (): void => place();
        const box = (): HTMLTextAreaElement | null | undefined => el.offsetParent?.querySelector('textarea');
        queueMicrotask(() => box()?.addEventListener('scroll', on));
        window.addEventListener('resize', on);
        window.visualViewport?.addEventListener('resize', on);
        window.visualViewport?.addEventListener('scroll', on);
        onCleanup(() => {
          box()?.removeEventListener('scroll', on);
          window.removeEventListener('resize', on);
          window.visualViewport?.removeEventListener('resize', on);
          window.visualViewport?.removeEventListener('scroll', on);
        });
        return (
          <div data-kit="prompt-suggest" data-place={props.place} ref={el}>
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
