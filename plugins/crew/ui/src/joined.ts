// "X joined your crew · Open" (v1), never for the member already on screen (R5-04, the R3-06 class): on the cloud the
// add lands a second or so after the dialog closes, and the member opened meanwhile read the toast's Open under their
// own page. Shown, it goes as soon as their page opens, and stops watching at the first other page.
import { effect, untracked, type Nav } from '@wisp/client';

/** Whether the main pane shows the member `id` (navigation holds its key, `<peer>:<id>`). */
export function memberOnScreen(nav: Nav, id: string): boolean {
  const m = nav.main as { readonly kind?: string; readonly id?: unknown };
  if (m.kind !== 'crew' || !id) return false;
  const key = String(m.id ?? '');
  return key === id || key.slice(key.indexOf(':') + 1) === id;
}

/** Says the toast `show` makes unless member `id` is on screen; dismisses it when their page opens before it goes. */
export function sayJoined(o: { readonly id: string; readonly nav: () => Nav; readonly show: () => string; readonly dismiss: (toast: string) => void }): void {
  if (memberOnScreen(untracked(o.nav), o.id)) return;
  const toast = o.show();
  const at = untracked(o.nav).main;
  let stop: (() => void) | undefined;
  let done = false;
  stop = effect(() => {
    const nav = o.nav();
    if (done || nav.main === at) return;
    done = true;
    if (memberOnScreen(nav, o.id)) o.dismiss(toast);
    queueMicrotask(() => stop?.());
  });
  if (done) stop();
}
