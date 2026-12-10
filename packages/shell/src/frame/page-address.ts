// Where a task's page (`http://localhost:<port>/…` on the task's own computer) loads from in this window (ADR-0205).
// A task of this wisp: its localhost is this computer's when the window is on loopback (the desktop app, the browser on
// localhost). A task of another computer (a sandbox, a machine): never this computer's localhost; the plugins'
// `previewAddresses` say where (wisp.machines: a port of this wisp forwarded to that computer's). One that maps it to
// this wisp's loopback while the window is elsewhere (a grid box's page) is asked of again as this wisp's own page.
// undefined: nowhere this window reaches yet (the forward is still opening, nothing maps it).
import { entityKey, ownerOf } from '@wisp/client';
import type { ShellContext } from '../contract.ts';

const LOOPBACK = /^(localhost|127\.\d+\.\d+\.\d+|\[::1\]|0\.0\.0\.0)$/i;

/** a URL (or a window's address) on loopback */
export function onLoopback(url: string): boolean {
  try {
    return LOOPBACK.test(new URL(url).hostname);
  } catch {
    return false;
  }
}

/** Called once per task (the mappings it sets up read reactively): the function says where `url` loads from here. */
export function pageAddress(
  shell: Pick<ShellContext, 'previewAddresses'>,
  home: string,
  task: string,
  here: string = typeof document === 'undefined' ? '' : document.baseURI,
): (url: string) => string | undefined {
  const defs = shell.previewAddresses?.()() ?? [];
  const local = onLoopback(here);
  const ours = ownerOf(task) === home;
  const maps = defs.map((d) => d.map({ client: d.client, task }));
  let homeMaps: ((url: string) => string | undefined)[] | undefined;
  const first = (ms: readonly ((url: string) => string | undefined)[], url: string): string | undefined => {
    for (const m of ms) {
      const at = m(url);
      if (at) return at;
    }
    return undefined;
  };
  return (url) => {
    if (ours) return first(maps, url) ?? (local ? url : undefined);
    const at = first(maps, url);
    if (!at || local || !onLoopback(at)) return at;
    homeMaps ??= defs.map((d) => d.map({ client: d.client, task: entityKey(home as never, 'page') }));
    return first(homeMaps, at);
  };
}

/** An answer's `preview` block (its `previewUrl`: undefined loads the URL as written): this wisp's own task as before,
 *  only what a plugin maps; another computer's loopback page blank until its forward opens, never this computer's. */
export function blockPreview(at: (url: string) => string | undefined, far: boolean): (url: string) => string | undefined {
  return (url) => {
    const to = at(url);
    if (to || !far) return to === url ? undefined : to;
    return onLoopback(url) ? 'about:blank' : undefined;
  };
}
