// A finger's tap outside an open menu closes it and stops there (IOS-19): iOS's and Android's menus swallow the tap
// that dismisses them. Zag closes a menu on a touch's click at the document, after the click already ran on what was
// under the finger (a task row opened as the You menu closed). Here the touch's click is caught first, on the window's
// capture: the menu closes and nothing under it hears the click. A mouse click outside goes on as on a desktop.

/** Binds it while the page lives; `open` says whether the menu is open, `close` closes it. Returns the stop. */
export function tapOutsideCloses(o: { readonly open: () => boolean; readonly close: () => void; readonly win?: Window }): () => void {
  const w = o.win ?? window;
  let tapped = false;
  // a press in the menu's own parts (its trigger, its rows, a flyout: Zag marks them all) is the menu's
  const inside = (t: EventTarget | null): boolean => t instanceof Element && t.closest("[data-scope='menu']") !== null;
  const down = (e: PointerEvent): void => {
    tapped = e.pointerType === 'touch' && o.open() && !inside(e.target);
  };
  const click = (e: MouseEvent): void => {
    if (!tapped) return;
    tapped = false;
    if (!o.open() || inside(e.target)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    o.close();
  };
  w.addEventListener('pointerdown', down, true);
  w.addEventListener('click', click, true);
  return () => {
    w.removeEventListener('pointerdown', down, true);
    w.removeEventListener('click', click, true);
  };
}
