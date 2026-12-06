// Live guest links (ADR-0181) as the owner's UI reads them: the task's `ext["wisp.share.guest"]` slot (wisp.share
// writes it; plugins/share/api/bindings/share/Slot.ts), from the synced task row. Pure: every reader goes through it.
import { entityKey, ownerOf, type EntityKey, type ExtensionId, type PeerId } from '@wisp/client';

/** The task's slot for its guest link. */
export const SLOT = 'wisp.share.guest';
/** The switch (off by default, D-0023). */
export const SWITCH = 'share.guestLinks';
/** The switch's row on the computer that holds the task (`<peer>:<id>`): a phone or another computer showing the task
 *  reads that computer's setting, not its own (`home`); a bare id is home's. */
export function switchKey(home: PeerId, session: string | undefined): EntityKey {
  return entityKey(session?.includes(':') ? ownerOf(session) : home, SWITCH);
}
/** The overlay with the link (from the task's ⋯ menu; a sheet on a phone). */
export const GUEST_VIEW = 'stuff.guest' as ExtensionId;

export type Ended = 'stopped' | 'replaced' | 'archived' | 'deleted' | 'expired';

/** plugins/share/api/bindings/share/Link.ts */
export interface GuestLink {
  readonly id: string;
  readonly hash: string;
  readonly madeAt: number;
  readonly expiresAt: number;
  readonly openedAt?: number;
  readonly endedAt?: number;
  readonly ended?: Ended;
}

/** plugins/share/api/bindings/share/Request.ts */
export interface GuestRequest {
  readonly id: string;
  readonly link: string;
  readonly text: string;
  readonly at: number;
  readonly state: 'waiting' | 'sent' | 'dismissed';
  readonly decidedAt?: number;
}

export interface GuestSlot {
  readonly link?: GuestLink;
  readonly requests: readonly GuestRequest[];
}

/** plugins/share/api/bindings/share/GuestShared.ts: a live link with its URL (the owner's, from share.guestOf). */
export interface GuestShared {
  readonly id: string;
  readonly url: string;
  readonly madeAt: number;
  readonly expiresAt: number;
  readonly openedAt?: number;
}

/** plugins/share/api/bindings/share/GuestOf.ts */
export interface GuestOf {
  readonly link?: GuestShared;
  readonly requests: readonly GuestRequest[];
  /** what's missing before a link can be made ('' when nothing is) */
  readonly needs: string;
}

const obj = (v: unknown): Readonly<Record<string, unknown>> | undefined => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : undefined);

/** The slot of a synced task row (`body.ext`, or `ext` on a flat row); empty when it has none. */
export function slotOf(row: unknown): GuestSlot {
  const r = obj(row);
  const ext = obj(obj(r?.['body'])?.['ext']) ?? obj(r?.['ext']);
  const s = obj(ext?.[SLOT]);
  const requests = Array.isArray(s?.['requests']) ? (s['requests'] as GuestRequest[]).filter((q) => q && typeof q.id === 'string') : [];
  const link = obj(s?.['link']) as GuestLink | undefined;
  return { ...(link && typeof link.id === 'string' && { link }), requests };
}

/** The link, while it works: not ended and not past its day. */
export function liveLink(s: GuestSlot, now: number): GuestLink | undefined {
  const l = s.link;
  return l && !l.ended && now < l.expiresAt ? l : undefined;
}

/** What waits for the owner's Send or Dismiss, oldest first, less what was just decided here. */
export function waiting(s: GuestSlot, decided: ReadonlySet<string> = new Set()): readonly GuestRequest[] {
  return s.requests.filter((r) => r.state === 'waiting' && !decided.has(r.id)).sort((a, b) => a.at - b.at);
}

/** Whole hours left (at least 1 while it lives): "ends in 23 h". */
export function hoursLeft(expiresAt: number, now: number): number {
  return Math.max(1, Math.ceil((expiresAt - now) / 3_600_000));
}
