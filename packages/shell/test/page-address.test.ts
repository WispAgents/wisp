import { expect, test } from 'vitest';
import { ownerOf, type PluginClient } from '@wisp/client';
import { blockPreview, pageAddress } from '../src/frame/page-address.ts';
import type { PreviewAddressDef } from '../src/contract.ts';

const client = { home: 'home' } as unknown as PluginClient;
// a forward (wisp.machines): another computer's localhost:<p> → this wisp's localhost:<p+1000>
const forward: PreviewAddressDef = {
  id: 'forward',
  map: ({ task }) => (url) => {
    if (ownerOf(task) === 'home') return undefined;
    const u = new URL(url);
    return u.hostname === 'localhost' ? `http://localhost:${Number(u.port) + 1000}${u.pathname}` : undefined;
  },
};
// a grid box (wisp.grid-client): this wisp's localhost:<p> → its preview address, off loopback only
const box = (here: string): PreviewAddressDef => ({
  id: 'box',
  map: ({ task }) => (url) => {
    if (ownerOf(task) !== 'home' || new URL(here).hostname === 'localhost') return undefined;
    return `https://p${new URL(url).port}--ada.grid.example${new URL(url).pathname}`;
  },
});
const shellOf = (defs: PreviewAddressDef[]) => ({ previewAddresses: () => () => defs.map((d) => ({ ...d, plugin: d.id, client })) });

test('a_task_of_this_wisp_loads_as_written_on_loopback_and_nowhere_off_it_unless_mapped', () => {
  expect(pageAddress(shellOf([forward]), 'home', 'home:t1', 'http://localhost:4477/')('http://localhost:5173/a')).toBe('http://localhost:5173/a');
  expect(pageAddress(shellOf([forward]), 'home', 'home:t1', 'https://ada.grid.example/')('http://localhost:5173/a')).toBeUndefined();
  const far = 'https://ada.grid.example/';
  expect(pageAddress(shellOf([forward, box(far)]), 'home', 'home:t1', far)('http://localhost:5173/a')).toBe('https://p5173--ada.grid.example/a');
});

test('another_computer_s_task_never_loads_this_computer_s_localhost', () => {
  // nothing maps it (no forward yet): nowhere, never the user's own localhost:5173
  expect(pageAddress(shellOf([]), 'home', 'sbx:t1', 'http://localhost:4477/')('http://localhost:5173/a')).toBeUndefined();
  expect(pageAddress(shellOf([forward]), 'home', 'sbx:t1', 'http://localhost:4477/')('http://localhost:5173/a')).toBe('http://localhost:6173/a');
});

test('a_forward_to_this_wisp_s_loopback_from_a_window_elsewhere_is_mapped_again_as_this_wisp_s_page', () => {
  const far = 'https://ada.grid.example/';
  expect(pageAddress(shellOf([forward, box(far)]), 'home', 'sbx:t1', far)('http://localhost:5173/a')).toBe('https://p6173--ada.grid.example/a');
  // nothing maps it from there: nowhere (the window's localhost isn't the keeping wisp's)
  expect(pageAddress(shellOf([forward]), 'home', 'sbx:t1', far)('http://localhost:5173/a')).toBeUndefined();
});

test('an_answer_s_preview_of_another_computer_s_page_stays_blank_until_its_forward_opens', () => {
  const none = (): undefined => undefined;
  expect(blockPreview(none, true)('http://localhost:5173/a')).toBe('about:blank');
  expect(blockPreview(none, true)('https://example.com/')).toBeUndefined();
  expect(blockPreview(() => 'http://localhost:6173/a', true)('http://localhost:5173/a')).toBe('http://localhost:6173/a');
  // this wisp's own task: as before, a page loads as written unless a plugin maps it
  expect(blockPreview((u) => u, false)('http://localhost:5173/a')).toBeUndefined();
  expect(blockPreview(none, false)('http://localhost:5173/a')).toBeUndefined();
  expect(blockPreview(() => 'https://p5173--ada.grid.example/a', false)('http://localhost:5173/a')).toBe('https://p5173--ada.grid.example/a');
});
