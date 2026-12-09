// New task fetches its project's remote while you type (v1 launcher.js warmLaunch, F-comp-43): at most every 30 s
// a folder, a new folder at once, nothing with No folder or in place.
import { expect, test } from 'vitest';
import { AHEAD_AFTER_MS, TYPING_GAP_MS, warm, warmer, WARM_EVERY_MS } from '../src/frame/warm.ts';

test('typing in new task warms its project once per 30 s a folder_v1_launch_warm', () => {
  let now = 1_000;
  const sent: string[] = [];
  const w = warmer(() => now, (p) => sent.push(p));
  w('/code/app');
  w('/code/app');
  now += WARM_EVERY_MS - 1;
  w('/code/app');
  expect(sent).toEqual(['/code/app']);
  w('/code/site'); // another project: at once
  now += WARM_EVERY_MS;
  w('/code/site');
  w(undefined); // No folder, or in place
  expect(sent).toEqual(['/code/app', '/code/site', '/code/site']);
  expect(warm.id).toBe('worktrees.warm');
});

// ADR-0198 (A2): the worktree is asked for ahead once the draft has been typed ~1.5 s, never on the first key; once per
// 30 s a folder; a long pause starts the count again.
test('a draft typed a while asks for its worktree made ahead', () => {
  let now = 0;
  const sent: [string, boolean][] = [];
  const w = warmer(() => now, (p, a) => sent.push([p, a]));
  w('/code/app');
  now = AHEAD_AFTER_MS - 1;
  w('/code/app');
  expect(sent).toEqual([['/code/app', false]]);
  now = AHEAD_AFTER_MS;
  w('/code/app');
  now += 500;
  w('/code/app');
  expect(sent).toEqual([['/code/app', false], ['/code/app', true]]);
  // left and come back to: typing starts again, and the 30 s since its last ask have passed
  now += TYPING_GAP_MS + WARM_EVERY_MS;
  w('/code/app');
  expect(sent.filter(([, a]) => a)).toHaveLength(1);
  now += AHEAD_AFTER_MS;
  w('/code/app');
  expect(sent.filter(([, a]) => a)).toHaveLength(2);
  expect(warm.wire?.({ peer: 'h', path: '/p', ahead: true, mode: 'auto' })).toEqual({ path: '/p', ahead: true, mode: 'auto' });
  expect(warm.wire?.({ peer: 'h', path: '/p' })).toEqual({ path: '/p' });
});
