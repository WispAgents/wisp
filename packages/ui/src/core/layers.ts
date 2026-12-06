// The open overlay on top (a menu, a sheet, a dialog, a list, a popover, the iPhone's context menu), for a phone's Back
// (R2-01): Back closes only that, as Escape does, and never also goes back a page or leaves the app. The overlays are
// Zag's dismissable layers (each content node carries `--layer-index` while it's in Zag's stack) and the kit's context
// menu; a copy playing its exit (`data-leaving`, motion/leave.ts) is no longer open.

const CONTEXT = "[data-kit='context-menu']";
const MENUS = new Set(['menu', 'listbox', 'popover', 'context-menu', 'select-sheet', 'sheet-menu']);

function shown(el: HTMLElement): boolean {
  return el.isConnected && !el.hidden && el.getAttribute('data-state') !== 'closed' && el.closest('[data-leaving]') === null;
}

/** The overlay on top, if one is open. */
export function topLayer(doc: Document | undefined = globalThis.document): HTMLElement | undefined {
  if (!doc) return undefined;
  let top: HTMLElement | undefined;
  let at = -1;
  for (const el of doc.querySelectorAll<HTMLElement>('[style*="--layer-index"]')) {
    if (!shown(el)) continue;
    const i = Number(el.style.getPropertyValue('--layer-index'));
    if (Number.isFinite(i) && i >= at) [top, at] = [el, i];
  }
  // the context menu sits over everything it was opened from (its own Portal, after the page's layers)
  const context = [...doc.querySelectorAll<HTMLElement>(CONTEXT)].find(shown);
  return context ?? top;
}

/** Closes the overlay on top as its Escape does (a submenu steps back out first). True when one was open: that Back is
 *  taken, even by an overlay that stays (a pending confirm), so it never also navigates. */
export function closeTopLayer(doc: Document | undefined = globalThis.document): boolean {
  const el = topLayer(doc);
  if (!el) return false;
  // from what has the focus in it, as a key would be: a submenu steps back out, a field that answers Escape answers it
  // (the overlays listen on the document's capture; Solid's handlers on its bubbling, so it bubbles on). Handled at the
  // overlay's edge: the page's own Escape (Back, leave selection) skips a handled key, so it never also goes back.
  // A phone page inside it that steps back itself (data-escape: a Settings pane, whose Back is the list) answers it when
  // the focus is nowhere in particular (R3-01: Back from Settings → Notifications closed Settings).
  const focus = doc?.activeElement;
  const page = el.querySelector<HTMLElement>("[data-kit='phone-page'][data-escape]");
  const from = focus instanceof (el.ownerDocument.defaultView?.HTMLElement ?? HTMLElement) && el.contains(focus) ? focus : (page ?? el);
  const edge = (e: Event): void => e.preventDefault();
  el.addEventListener('keydown', edge);
  const Key = el.ownerDocument.defaultView?.KeyboardEvent ?? KeyboardEvent;
  try {
    from.dispatchEvent(new Key('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
  } finally {
    el.removeEventListener('keydown', edge);
  }
  return true;
}

/** The app went to the background: an open menu closes (Android's menus don't outlive Home); a sheet or dialog stays,
 *  with what was typed in it. */
export function closeMenus(doc: Document | undefined = globalThis.document): void {
  const el = topLayer(doc);
  if (!el) return;
  const kind = el.getAttribute('data-kit') ?? '';
  if (MENUS.has(kind) || el.getAttribute('role') === 'menu') closeTopLayer(doc);
}
