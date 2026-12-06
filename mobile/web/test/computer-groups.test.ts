// *Show tasks from* in the Computers screen's groups: an account's computers under its name, the rest Over SSH,
// v1's copies of an account's computers in none.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { peerId, type PeerId } from '@wisp/client';
import type { Computer } from '../src/bridge.ts';
import type { CloudAccount } from '../src/cloud.ts';
import { computerGroups } from '../src/computer-groups.ts';

test('groups_by_account: each account (box first), then Over SSH; the v1 copy is left out', () => {
  const a: CloudAccount = { key: 'https://grid#ada', grid: 'https://grid', handle: 'ada', name: 'Ada' };
  const list = [
    { id: 'v1', kind: 'grid', name: 'wisp Cloud', url: 'https://ada.grid' },
    { id: 'mac', kind: 'grid', name: 'MacBook', url: 'https://mac--ada.grid', computer: 'mac', account: a.key },
    { id: 'box', kind: 'grid', name: 'Your cloud wisp', url: 'https://ada.grid', account: a.key },
    { id: 'studio', kind: 'ssh', name: 'Studio', target: 'me@studio' },
  ] as unknown as Computer[];
  const peers = new Map<string, PeerId>(list.map((c) => [c.id, peerId(`p-${c.id}`)]));
  const g = computerGroups(list, [a], peers, (k) => k);
  assert.deepEqual(g, [
    { title: 'Ada', peers: ['p-box', 'p-mac'], cloud: ['p-box'] }, // R2-18: the box is drawn with the cloud icon, the Mac not
    { title: 'phone.computers.ssh', peers: ['p-studio'] },
  ]);
});
