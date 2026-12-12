// The stuff card's Open on a file My Stuff has no viewer for (an APK an agent built) downloads in place, so the task
// stays open; the rest still opens My Stuff's page on the item.
import { expect, test } from 'vitest';
import type { PeerHttp } from '@wisp/client';
import { downloadsHere, fileSrc, stuffFilePath } from '../src/frame/stuff-here.ts';

test('only a file My Stuff would just download is downloaded from the card_stuff_card_download_in_place', () => {
  expect(downloadsHere({ kind: 'file', mime: 'application/octet-stream', name: 'hello-debug.apk' })).toBe(true);
  expect(downloadsHere({ kind: 'file', mime: 'application/zip', name: 'site.zip' })).toBe(true);
  for (const it of [
    { kind: 'app' },
    { kind: 'link' },
    { kind: 'image', mime: 'image/png' },
    { kind: 'video', mime: 'video/mp4' },
    { kind: 'doc', excerpt: '# Plan' }, // a text: My Stuff shows it
    { kind: 'file', mime: 'application/pdf' }, // a PDF: My Stuff opens it in a tab
    { kind: 'file', pending: true }, // still uploading
  ]) {
    expect(downloadsHere(it), JSON.stringify(it)).toBe(false);
  }
  expect(downloadsHere(undefined)).toBe(false); // not synced yet: My Stuff's page finds it
  expect(stuffFilePath('a b', 3)).toBe('/api/stuff/a%20b/file?r=3&download=1');
});

test('the download URL: the page’s route, another computer’s through this wisp, or the transport’s (phone app)_stuff_card_download_in_place', async () => {
  const page = { send: async () => null } as unknown as PeerHttp; // no media(): the page's own routes work
  expect(await fileSrc({}, page, 'me', 'me', '/api/stuff/x/file?r=1&download=1')).toBe('/api/stuff/x/file?r=1&download=1');
  expect(await fileSrc({}, page, 'me', 'mac', '/api/stuff/x/file?r=1&download=1')).toBe('/api/peer/mac/api/stuff/x/file?r=1&download=1');
  const phone = { send: async () => null, media: async (p: string) => `http://127.0.0.1:4931${p}&sig=1` } as unknown as PeerHttp;
  expect(await fileSrc({}, phone, 'me', 'me', '/api/stuff/y/file?r=2&download=1')).toBe('http://127.0.0.1:4931/api/stuff/y/file?r=2&download=1&sig=1');
});
