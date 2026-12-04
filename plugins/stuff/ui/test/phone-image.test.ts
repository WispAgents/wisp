// QA r2 phone #13: on the phone apps every My Stuff tile was a grey box with the kind's glyph, even the "sunset"
// picture: the phone screen got an icon only. A picture shows its file and an app its cover, as the page's cards do
// (thumbOf); a still-arriving picture and every other kind keep their glyph.
import { expect, test } from 'vitest';
import { createMemo, createRoot } from 'solid-js';
import type { EntityKey, PluginClient } from '@wisp/client';
import { phoneImage, phoneThumb } from '../src/card.ts';
import { srcNow, srcOf } from '../src/media.ts';
import type { Item } from '../src/types.ts';

const item = (o: Partial<Item>): Item => ({ id: 'x1', kind: 'doc', name: 'n', title: 't', at: 1, rev: 2, ...o }) as Item;

test('a_picture_or_an_apps_cover_is_its_phone_thumbnail', () => {
  expect(phoneImage(item({ id: 'sun', kind: 'image', name: 'sunset.jpg' }))).toBe('/api/stuff/sun/file?r=2');
  expect(phoneImage(item({ id: 'ap', kind: 'app', cover: true } as Partial<Item>))).toBe('/api/stuff/ap/cover?r=2');
  expect(phoneImage(item({ id: 'ap', kind: 'app' }))).toBeUndefined();
  expect(phoneImage(item({ kind: 'image', pending: true } as Partial<Item>))).toBeUndefined();
  expect(phoneImage(item({ kind: 'doc' }))).toBeUndefined();
});

// QA phone r3 #5: apps, docs and code get the desktop card's preview on their tile; links, files and pictures still
// arriving keep the glyph (a picture is its image)
test('a_doc_code_or_app_tile_shows_the_desktop_cards_preview', () => {
  expect(phoneThumb(item({ kind: 'doc', excerpt: '# Notes', name: 'n.md' } as Partial<Item>))?.kind).toBe('doc');
  expect(phoneThumb(item({ kind: 'code', excerpt: 'const a = 1', name: 's.js' } as Partial<Item>))?.kind).toBe('code');
  expect(phoneThumb(item({ kind: 'app', title: 'Hello' }))).toMatchObject({ kind: 'app', initial: 'H' });
  expect(phoneThumb(item({ kind: 'image', name: 'x.jpg' })), 'a picture is its image').toBeUndefined();
  expect(phoneThumb(item({ kind: 'file', name: 'b.zip' }))).toBeUndefined();
});

// Owner, 2026-12-04: on the phone app every picture tile still showed the glyph. The tile's <img> had the relative
// `/api/stuff/<id>/file`, which on the phone's page (https://localhost) hits the app's own bundle and carries no device
// token. The computer's transport now gives the URL (a tunnel's address, a grid-signed link), as answer pictures do;
// on a page wisp serves the relative route stays, and another computer's item goes through `/api/peer/<m>`.
const fakeClient = (media?: (p: string) => Promise<string>): PluginClient =>
  ({ home: 'mac', http: () => ({ send: () => Promise.resolve(null), events: () => (async function* () {})(), ...(media && { media }) }) }) as unknown as PluginClient;

test('a_picture_tile_on_the_phone_loads_the_url_its_computers_transport_gives_not_the_relative_route', async () => {
  const signed = (p: string): Promise<string> => Promise.resolve(`https://mo.grid.test${p}&_gs=x`);
  const c = fakeClient(signed);
  const key = 'mac:sun' as EntityKey;
  const sun = item({ id: 'sun', kind: 'image', name: 'sunset.jpg' });
  await createRoot(async (dispose) => {
    const tile = createMemo(() => phoneImage(sun, srcOf(c, key)));
    expect(tile(), 'asked for: the glyph, never the relative route').toBeUndefined();
    await Promise.resolve();
    expect(tile()).toBe('https://mo.grid.test/api/stuff/sun/file?r=2&_gs=x');
    dispose();
  });
  expect(await srcNow(c, key, '/api/stuff/sun/file?r=2&download=1')).toBe('https://mo.grid.test/api/stuff/sun/file?r=2&download=1&_gs=x');
});

test('on_a_page_wisp_serves_a_picture_keeps_the_relative_route_through_its_own_computer', async () => {
  const c = fakeClient();
  const sun = item({ id: 'sun', kind: 'image', name: 'sunset.jpg' });
  expect(phoneImage(sun, srcOf(c, 'mac:sun' as EntityKey))).toBe('/api/stuff/sun/file?r=2');
  expect(phoneImage(sun, srcOf(c, 'pc:sun' as EntityKey))).toBe('/api/peer/pc/api/stuff/sun/file?r=2');
  expect(await srcNow(c, 'pc:sun' as EntityKey, '/api/stuff/sun/file?r=2')).toBe('/api/peer/pc/api/stuff/sun/file?r=2');
});
