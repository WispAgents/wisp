// The `stuff` card's Open on a file wisp can't show (an APK, a zip, an installer): it downloads where the card is, so
// the task stays open (the phone app saves it to Download/wisp and its toast's Open shows it in Files). Everything
// My Stuff shows (an app, a link, a picture, a video, a text, a PDF) still opens My Stuff's page on the item.
import type { PeerHttp } from '@wisp/client';
import { peerMedia } from './media-src.ts';

/** The part of a `stuff.item` row (wisp.stuff's StuffView) this reads. */
export interface StuffFileRow {
  readonly id?: string;
  readonly kind?: string;
  readonly mime?: string;
  readonly name?: string;
  readonly rev?: number;
  readonly excerpt?: unknown;
  readonly pending?: boolean;
}

const SHOWN = new Set(['app', 'link', 'image', 'video']);

/** My Stuff's Open (open-here.ts) would only download it: an item with no viewer there. */
export const downloadsHere = (it: StuffFileRow | undefined): it is StuffFileRow =>
  !!it && !it.pending && !SHOWN.has(it.kind ?? '') && typeof it.excerpt !== 'string' && it.mime !== 'application/pdf';

/** wisp.stuff's file route, as a download (its card.ts `fileUrl`) */
export const stuffFilePath = (id: string, rev?: number): string => `/api/stuff/${encodeURIComponent(id)}/file?r=${rev ?? 1}&download=1`;

/** The URL to fetch `path` on `peer` from this page: its own route (another computer's through this wisp), or the one
 *  the peer's transport gives where no wisp serves the page (the phone app). */
export async function fileSrc(owner: object, http: PeerHttp, home: string, peer: string, path: string): Promise<string> {
  const rel = peer && peer !== home ? `/api/peer/${encodeURIComponent(peer)}${path}` : path;
  const cached = peerMedia(owner, http, peer, path, Date.now());
  if (cached === 'relative') return rel;
  if (cached) return cached;
  return (await http.media?.(path)) ?? rel;
}
