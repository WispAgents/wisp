import { describe, expect, it } from 'vitest';
import { signal, type Json } from '@wisp/client';
import { asking, enabledSwitch, paired, PENDING_MS, type PairRow } from '../src/types.ts';

const row = (id: string, state: PairRow['state'], created_at: number, last_used = 0): PairRow => ({ id, name: id, origin: 'chrome-extension://x', state, code: '0042', created_at, last_used });

describe('wisp for Chrome rows', () => {
  it('asks only for requests still in their ten minutes, oldest first', () => {
    const now = PENDING_MS * 3;
    const rows = [row('b', 'pending', now - 10), row('a', 'pending', now - 20), row('old', 'pending', now - PENDING_MS), row('p', 'paired', 0), row('d', 'denied', now)];
    expect(asking(rows, now).map((r) => r.id)).toEqual(['a', 'b']);
  });
  it('lists paired browsers by their last use, one collecting its key too', () => {
    const rows = [row('x', 'paired', 1, 100), row('y', 'paired', 2, 300), row('z', 'allowed', 3), row('w', 'pending', 4)];
    expect(paired(rows).map((r) => r.id)).toEqual(['y', 'x', 'z']);
  });
  it('the switch writes true / false, which browser.enabled (a bool) accepts, and reads either form', () => {
    const wrote: Json[] = [];
    const v = signal<Json>(null);
    const sw = enabledSwitch({ value: () => v(), set: (x) => void wrote.push(x) });
    const read = sw.value as () => boolean;
    expect(read()).toBe(false);
    sw.set(true);
    sw.set(false);
    expect(wrote).toEqual([true, false]);
    v(true);
    expect(read()).toBe(true);
    v('on');
    expect(read()).toBe(true);
    v('off');
    expect(read()).toBe(false);
  });
});
