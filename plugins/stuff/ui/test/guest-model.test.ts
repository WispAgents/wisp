// ADR-0181: what the owner's UI reads of a task's live guest link (its `wisp.share.guest` slot on the synced row).
import { describe, expect, it } from 'vitest';
import { hoursLeft, liveLink, slotOf, waiting, type GuestRequest } from '../src/guest/model.ts';

const H = 3_600_000;
const link = { id: 'g1', hash: 'h', madeAt: 0, expiresAt: 24 * H };
const req = (id: string, at: number, state: GuestRequest['state'] = 'waiting'): GuestRequest => ({ id, link: 'g1', text: `t${id}`, at, state });

describe('guest links on a task row', () => {
  it('reads the slot from body.ext, or ext on a flat row, and nothing from a row without one', () => {
    expect(slotOf({ body: { ext: { 'wisp.share.guest': { link, requests: [] } } } }).link?.id).toBe('g1');
    expect(slotOf({ ext: { 'wisp.share.guest': { requests: [req('r1', 1)] } } }).requests).toHaveLength(1);
    expect(slotOf(undefined)).toEqual({ requests: [] });
    expect(slotOf({ body: { ext: { 'wisp.share.guest': { link: 'junk', requests: 'junk' } } } })).toEqual({ requests: [] });
  });

  it('a link works until it ends or its day passes', () => {
    expect(liveLink({ link, requests: [] }, 24 * H - 1)?.id).toBe('g1');
    expect(liveLink({ link, requests: [] }, 24 * H)).toBeUndefined();
    expect(liveLink({ link: { ...link, ended: 'stopped' }, requests: [] }, 1)).toBeUndefined();
  });

  it('the dock shows what waits, oldest first, less what was just decided here', () => {
    const s = { requests: [req('b', 2), req('a', 1), req('c', 3, 'sent'), req('d', 4, 'dismissed')] };
    expect(waiting(s).map((r) => r.id)).toEqual(['a', 'b']);
    expect(waiting(s, new Set(['a'])).map((r) => r.id)).toEqual(['b']);
  });

  it('says whole hours left, at least one', () => {
    expect(hoursLeft(24 * H, 0)).toBe(24);
    expect(hoursLeft(24 * H, 1)).toBe(24);
    expect(hoursLeft(24 * H, 24 * H - 1)).toBe(1);
  });
});
