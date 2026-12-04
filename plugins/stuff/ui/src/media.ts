// A kept thing's bytes for a plain <img>, <video>, a download link or Copy picture. On a page its computer serves
// (the browser, the desktop app), the relative route works (`/api/peer/<m>` in front for another computer's). The
// phone app's page (https://localhost) is served by no wisp, and a plain <img> can't send the device's token: the
// computer's transport gives an absolute URL instead (a tunnel's local address, or a grid-signed one), as an answer's
// pictures get theirs (@wisp/shell peerMedia). Without this every picture tile on the phone was the kind's glyph.
import { ownerOf, type EntityKey, type PluginClient } from '@wisp/client';
import { peerMedia } from '@wisp/shell/pure';

/** `/api/stuff/…` → the URL to load; undefined while it's asked for (the tile keeps its glyph) or when it failed */
export type Src = (path: string) => string | undefined;

/** The route the page asks when its computer serves it: another computer's item goes through this wisp. */
export function relativeSrc(home: string, key: EntityKey, path: string): string {
  const peer = ownerOf(key);
  return peer && peer !== home ? `/api/peer/${encodeURIComponent(peer)}${path}` : path;
}

/** For rendering: live (reads a signal while the transport is asked), so the tile repaints once the URL comes. */
export function srcOf(c: PluginClient, key: EntityKey): Src {
  const peer = ownerOf(key);
  return (path) => {
    const got = peerMedia(c, c.http(peer), peer, path, Date.now());
    if (got === 'relative') return relativeSrc(c.home, key, path);
    return got ?? undefined;
  };
}

/** For an action (open the viewer, copy, download): the URL once it's known. */
export async function srcNow(c: PluginClient, key: EntityKey, path: string): Promise<string> {
  const peer = ownerOf(key);
  const cached = peerMedia(c, c.http(peer), peer, path, Date.now());
  if (cached === 'relative') return relativeSrc(c.home, key, path);
  if (cached) return cached;
  const asked = c.http(peer).media?.(path);
  return asked ? await asked : relativeSrc(c.home, key, path);
}
