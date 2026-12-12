// Where a floating layer (a menu, a select's list, a combobox's list, a popover, a tooltip, an anchored card) is drawn:
// inside the kit's Dialog or Sheet its control sits in, else on the page. A Dialog and a Sheet trap the focus
// (dialog-machine's trapFocus): a layer drawn on the page took the focus as the pointer reached one of its rows, the trap
// took it straight back, and the layer closed (a project's right-click menu in Switch project vanished before Edit
// project… could be clicked). Inside the surface the focus stays in the trap, and screen readers keep the layer too
// (the surface hides the rest of the page from them).
import { createEffect, createSignal, on, onMount, type Accessor } from 'solid-js';

/** the kit's focus-trapping surfaces: a Dialog's or a Sheet's content */
const TRAP = '[data-kit="dialog"][aria-modal="true"], [data-kit="sheet"][aria-modal="true"]';

/** The Dialog or Sheet `el` sits in, if any. */
export function trapOf(el: Element | null | undefined): HTMLElement | undefined {
  return el?.closest<HTMLElement>(TRAP) ?? undefined;
}

/** The surface the layer's control sits in: read once mounted and again as the layer opens (its control may have
 *  moved, or been drawn before its dialog was). Give it to the layer's `<Portal mount>`, and place the layer `fixed`
 *  while it has one (the surface's box clips what overflows it). */
export function useLayerHost(control: () => Element | null | undefined, open: () => boolean): Accessor<HTMLElement | undefined> {
  const [host, setHost] = createSignal<HTMLElement | undefined>();
  const read = (): void => void setHost(trapOf(control()));
  onMount(read);
  createEffect(on(open, (o) => o && read(), { defer: true }));
  return host;
}

/** `<Portal mount>` for a layer with this host. */
export const mountOf = (host: HTMLElement | undefined): Node => host ?? document.body;

/** `<Portal ref>`: the Portal's wrapper draws no box (in a Dialog it's no flex item, and the layer inside is placed
 *  against the window) and says what it is, so a surface's `:last-child` rules can skip it (android.css). */
export const layerRef = (el: HTMLElement): void => {
  el.dataset['kit'] = 'layer';
  el.style.display = 'contents';
};

/** The positioning strategy for a layer with this host (merged into Zag's `positioning`). */
export const strategyOf = (host: HTMLElement | undefined): { readonly strategy?: 'fixed' } => (host ? { strategy: 'fixed' } : {});
