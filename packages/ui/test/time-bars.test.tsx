// TimeBars (composites/TimeBars.tsx, ADR-0204): each step's wait then its work placed on the run's axis, the critical
// path flagged, a step that never ran a single tick and no bars, and the legend's three words.
import { expect, test } from 'vitest';
import { mount } from './helpers.tsx';
import { TimeBars, type TimeBar } from '../src/composites/TimeBars.tsx';

const bars: TimeBar[] = [
  { key: 'find', label: 'find', at: 0, wait: 0.5, work: 0.25, critical: true, value: '9m 41s', tip: 'find: waited 8m 40s' },
  { key: 'gate', label: 'gate', at: 0.75, wait: 0, work: 0, never: true, value: '—', tip: 'gate: skipped, never ran' },
];

test('time bars: a wait then its work on the run axis, the critical path flagged, a skipped step a tick', () => {
  const host = mount(() => <TimeBars label="Timeline" bars={bars} legend={['waiting', 'working', 'critical path']} />);
  const rows = [...host.querySelectorAll<HTMLElement>('[data-kit="time-bar"]')];
  expect(rows.map((r) => r.hasAttribute('data-critical'))).toEqual([true, false]);
  expect(rows[0]?.title).toBe('find: waited 8m 40s');
  const wait = rows[0]?.querySelector<HTMLElement>('[data-kit="time-bar-wait"]');
  const work = rows[0]?.querySelector<HTMLElement>('[data-kit="time-bar-work"]');
  expect([wait?.style.getPropertyValue('--k-at'), wait?.style.getPropertyValue('--k-w')]).toEqual(['0%', '50%']);
  expect([work?.style.getPropertyValue('--k-at'), work?.style.getPropertyValue('--k-w')]).toEqual(['50%', '25%']);
  expect(rows[1]?.querySelector('[data-kit="time-bar-work"]')).toBeNull();
  expect(rows[1]?.querySelector<HTMLElement>('[data-kit="time-bar-never"]')?.style.getPropertyValue('--k-at')).toBe('75%');
  expect([...host.querySelectorAll('[data-kit="time-bars-legend"] span')].map((s) => s.textContent)).toEqual(['waiting', 'working', 'critical path']);
  expect(host.querySelector('[data-kit="time-bars"]')?.getAttribute('aria-label')).toBe('Timeline');
});
