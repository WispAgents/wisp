// SideBySide (layout/SideBySide.tsx, ADR-0204): the page first, then the pane, named as a complementary landmark.
import { expect, test } from 'vitest';
import { mount } from './helpers.tsx';
import { SideBySide } from '../src/layout/SideBySide.tsx';

test('side by side: the page, then the pane as a named aside', () => {
  const host = mount(() => <SideBySide part="x.split" main={<p>board</p>} side={<p>debug</p>} sideLabel="Debug" />);
  const root = host.querySelector<HTMLElement>('[data-kit="side-by-side"]');
  expect(root?.dataset['part']).toBe('x.split');
  expect([...(root?.children ?? [])].map((c) => c.textContent)).toEqual(['board', 'debug']);
  expect(host.querySelector('aside')?.getAttribute('aria-label')).toBe('Debug');
  expect(host.querySelector('aside')?.dataset['part']).toBe('x.split.side');
});
