// Manual task ordering (`runtime.taskOrder`) in Needs you, Working, Scheduled and For later (Done and Archived
// ignore it): sections sorting, pure reorder operations (including property check over every drop position),
// placement cache invalidation, and row menu entries.
import { describe, expect, test } from 'vitest';
import { reordered } from '@wisp/ui/pure';
import { rowMenu } from '../src/model/menu.ts';
import { moveStep, moveToTop, normalizeTaskOrder, orderIdOf, reorderInSection, resetOrder } from '../src/model/order.ts';
import { createPlacement } from '../src/model/placement.ts';
import { ALL, sections, type Keyed } from '../src/model/sections.ts';
import type { EntityKey, Plan, Row, SessionRow } from '../src/types.ts';

const row = (id: string, o: Partial<SessionRow> = {}): Keyed => ({
  key: `local:${id}` as EntityKey,
  s: { id, title: id, agent: 'claude', state: 'review', createdAt: 1, updatedAt: 1, ...o } as SessionRow,
});

const plan = (id: string, at: number): Row<Plan> => ({
  id,
  kind: 'task',
  title: id,
  at,
} as Row<Plan>);

describe('task order in sections', () => {
  test('orders Needs you, Working, Scheduled (tasks and plans) and For later, while Done and Archived ignore it', () => {
    const all = [
      // Needs you: w (asking) naturally beats n2 (updatedAt 10) which beats n1 (updatedAt 1)
      row('n1', { updatedAt: 1 }),
      row('n2', { updatedAt: 10 }),
      row('nw', { state: 'waiting', updatedAt: 2 }),
      // Working: w2 (createdAt 20) naturally beats w1 (createdAt 5)
      row('w1', { state: 'running', createdAt: 5 }),
      row('w2', { state: 'running', createdAt: 20 }),
      // Scheduled: s1 (at 100) naturally beats plan p1 (at 200) which beats s2 (at 300)
      row('s1', { state: 'review', later: [{ id: 'l1', at: 100, text: 'check' }] }),
      row('s2', { state: 'review', later: [{ id: 'l2', at: 300, text: 'check' }] }),
      // For later: l2 (at 20) naturally beats l1 (at 5)
      row('l1', { state: 'review', forLater: { at: 5 } }),
      row('l2', { state: 'review', forLater: { at: 20 } }),
      // Done & Archived: newer updatedAt MUST win regardless of order
      row('d1', { state: 'done', updatedAt: 1 }),
      row('d2', { state: 'done', updatedAt: 50 }),
      row('a1', { state: 'done', archived: true, updatedAt: 1 }),
      row('a2', { state: 'done', archived: true, updatedAt: 50 }),
    ];
    const plans = [plan('p1', 200)];
    const order = ['n1', 'w1', 'p:p1', 's2', 'l1', 'd1', 'a1'];
    const sec = sections(all, ALL, plans, order);

    expect(sec.needs.map(orderIdOf)).toEqual(['n1', 'nw', 'n2']);
    expect(sec.working.map(orderIdOf)).toEqual(['w1', 'w2']);
    expect(sec.scheduled.map(orderIdOf)).toEqual(['p:p1', 's2', 's1']);
    expect(sec.forLater.map(orderIdOf)).toEqual(['l1', 'l2']);
    expect(sec.done.map(orderIdOf)).toEqual(['d2', 'd1']);
    expect(sec.archived.map(orderIdOf)).toEqual(['a2', 'a1']);
  });

  test('placement cache rebuilds when task order changes and stays cached otherwise', () => {
    const place = createPlacement();
    const a = row('a', { updatedAt: 1 });
    const b = row('b', { updatedAt: 10 });
    const base = { keys: [a.key, b.key], rows: [a.s, b.s], plans: [] as readonly Row<Plan>[], filter: ALL, filterKey: 'all' };

    const s1 = place({ ...base, order: [] });
    expect(s1.needs.map(orderIdOf)).toEqual(['b', 'a']);
    expect(place.builds()).toBe(1);

    // same contents, new array reference: cached
    const s2 = place({ ...base, order: [] });
    expect(s2).toBe(s1);
    expect(place.builds()).toBe(1);

    // order changes: rebuilds immediately
    const s3 = place({ ...base, order: ['a'] });
    expect(s3.needs.map(orderIdOf)).toEqual(['a', 'b']);
    expect(place.builds()).toBe(2);
  });
});

describe('pure reorder operations', () => {
  test('property: dragging any item before any other in a section yields the exact visual order and leaves other sections alone', () => {
    const natural = ['a', 'b', 'c', 'd', 'e'];
    const otherSec = ['w1', 'w2'];
    const initialOrders = [[], ['w1', 'w2'], ['a', 'w1'], ['w1', 'a', 'b', 'w2'], ['a', 'b', 'c', 'd', 'e']];

    const sortSection = (ids: readonly string[], order: readonly string[]): string[] => {
      const rank = new Map(order.map((id, i) => [id, i]));
      return [...ids].sort((x, y) => (rank.get(x) ?? Infinity) - (rank.get(y) ?? Infinity) || natural.indexOf(x) - natural.indexOf(y));
    };

    for (const init of initialOrders) {
      const before = sortSection(natural, init);
      for (const moved of before) {
        for (const target of [...before, undefined]) {
          const nextOrder = reorderInSection(init, before, moved, target);
          expect(sortSection(natural, nextOrder)).toEqual(reordered(before, moved, target));
          // every other section's relative order stays intact
          const otherBefore = init.filter((x) => otherSec.includes(x));
          const otherAfter = nextOrder.filter((x) => otherSec.includes(x));
          expect(otherAfter).toEqual(otherBefore);
        }
      }
    }
  });

  test('moveToTop, moveStep, resetOrder and normalizeTaskOrder', () => {
    expect(normalizeTaskOrder(['a', '', 1, 'b', 'a'])).toEqual(['a', 'b']);
    expect(moveToTop(['b', 'w1'], 'c')).toEqual(['c', 'b', 'w1']);
    expect(moveToTop(['b', 'stale'], 'c', new Set(['b', 'c']))).toEqual(['c', 'b']);
    expect(moveStep([], ['a', 'b', 'c'], 'b', -1)).toEqual(['b']);
    expect(moveStep([], ['a', 'b', 'c'], 'a', 1)).toEqual(['b', 'a']);
    expect(moveStep([], ['a', 'b', 'c'], 'a', -1)).toEqual([]);
    expect(resetOrder(['a', 'b'], 'a')).toEqual(['b']);
  });
});

describe('row menu reorder actions', () => {
  test('shows Move to top / up / down / Reset order for orderable rows and omits them when absent (Done)', () => {
    const s = row('a').s;
    const t = (k: string): string => k;
    const flatValues = (entries: readonly ReturnType<typeof rowMenu>[number][]): string[] =>
      entries.flatMap((e): string[] => {
        if (e.kind === 'separator') return [];
        if (e.kind === 'submenu' || e.kind === 'group') return flatValues(e.items);
        return [e.value];
      });

    const withOrder = flatValues(rowMenu({ s, t, plugins: [], keys: true, order: { canTop: true, canUp: true, canDown: true, ordered: true } }));
    expect(withOrder).toContain('move-top');
    expect(withOrder).toContain('move-up');
    expect(withOrder).toContain('move-down');
    expect(withOrder).toContain('reset-order');

    const doneMenu = flatValues(rowMenu({ s: { ...s, state: 'done' }, t, plugins: [], keys: true }));
    expect(doneMenu).not.toContain('move-top');
    expect(doneMenu).not.toContain('move-up');
    expect(doneMenu).not.toContain('move-down');
    expect(doneMenu).not.toContain('reset-order');
  });
});
