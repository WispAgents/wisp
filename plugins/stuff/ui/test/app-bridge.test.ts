// An app opened in My Stuff's window or on the phone's app screen answers wisp.* as a pinned pane does
// (panes/use-bridge.ts); its first call you haven't allowed yet asks with the Allow card (askFirst), once.
import { expect, test } from 'vitest';
import { askFirst } from '../src/panes/grant.ts';

test('an opened app asks first only for what it declared and you have not allowed yet', () => {
  const board = { uses: ['tasks:read', 'tasks:write'], allowed: [] as string[] };
  expect(askFirst(board, 'tasks.list')).toBe(true);
  expect(askFirst(board, 'tasks.watch')).toBe(true);
  expect(askFirst(board, 'tasks.launch')).toBe(true);
  // allowed already: the call goes straight to paneHost
  expect(askFirst({ ...board, allowed: ['tasks:read'] }, 'tasks.list')).toBe(false);
  // not declared in wisp-app.json: nothing to allow, paneHost refuses it in pane.js's words
  expect(askFirst(board, 'crew.list')).toBe(false);
  expect(askFirst({}, 'tasks.list')).toBe(false);
  // not a wisp call at all, nor a name every object has
  expect(askFirst(board, 'fs.read')).toBe(false);
  expect(askFirst(board, 'constructor')).toBe(false);
});
