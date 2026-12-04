// A phone's feed row runs its title to the time, less the time's width (--k-time-w): the row watches its own trailing
// time cell from its first frame. In column 2 alone the title took the pills' width too ("Bump the retry li…" over
// "8h"), and the memo that picked the time ran before the cells existed, so it was watched only a minute later.
import { expect, test, vi } from 'vitest';
import { Show, createSignal } from 'solid-js';
import { mount } from './helpers.tsx';

const ro = vi.hoisted(() => {
  const s: { seen: Set<Element> } = { seen: new Set() };
  class Fake {
    observe(el: Element): void {
      s.seen.add(el);
    }
    unobserve(el: Element): void {
      s.seen.delete(el);
    }
  }
  (globalThis as { ResizeObserver?: unknown }).ResizeObserver = Fake;
  return s;
});

import { ListRow, PlatformLookProvider, Text } from '../src/index.ts';

const tick = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

for (const look of ['android', 'ios'] as const) {
  test(`${look}_a_feed_rows_own_time_cell_is_watched_from_its_first_frame`, async () => {
    const root = mount(() => (
      <PlatformLookProvider look={() => look}>
        <ListRow layout="feed" title="Bump the retry limit" sub={<Text>sub</Text>} pills={<Text>Finished</Text>} time={<span data-kit="time">8h</span>} />
      </PlatformLookProvider>
    ));
    await tick();
    const time = root.querySelector('[data-kit="list-row"] > [data-kit="time"]');
    expect(time).not.toBeNull();
    expect(ro.seen.has(time as Element)).toBe(true);
  });
}

test('the_browsers_feed_row_without_quick_actions_watches_no_time', async () => {
  ro.seen.clear();
  mount(() => <ListRow layout="feed" title="Feed" pills={<Text>Finished</Text>} time={<span data-kit="time">30m</span>} />);
  await tick();
  expect(ro.seen.size).toBe(0);
});

// A task scheduled while on screen swaps its "2m" Time for a "10:02 PM" Text: the row watches the new cell, not the
// detached one (which reads 0 px, so the title ran under the time).
for (const look of ['android', 'ios'] as const) {
  test(`${look}_a_feed_row_watches_its_time_cell_after_it_is_swapped`, async () => {
    ro.seen.clear();
    const [ahead, setAhead] = createSignal(false);
    const root = mount(() => (
      <PlatformLookProvider look={() => look}>
        <ListRow
          layout="feed"
          title="Check CI later"
          pills={<Text>Report</Text>}
          time={
            <Show when={ahead()} fallback={<span data-kit="time">2m</span>}>
              <span data-part="list.row.time">10:02 PM</span>
            </Show>
          }
        />
      </PlatformLookProvider>
    ));
    await tick();
    setAhead(true);
    await tick();
    const time = root.querySelector('[data-kit="list-row"] > [data-part="list.row.time"]');
    expect(time).not.toBeNull();
    expect([...ro.seen]).toEqual([time]);
  });
}
