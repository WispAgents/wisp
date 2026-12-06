// PR #1383's safety net: a task page whose task can't be found (a made-up or stale id, a computer that's gone) is never
// a blank page. It shows the skeleton while the task may still come, then the task's short id, why, and a way back.
import { afterEach, expect, test } from 'vitest';
import { createClient, peerId, realTimers, type Timers } from '@wisp/client';
import { createToaster } from '@wisp/ui';
import { createShell, type ShellWindow } from '../src/shell.tsx';
import { nullPlatform } from '../src/platform/index.ts';
import type { Platform } from '../src/platform/types.ts';
import { GONE_MS, shortTaskId, taskPageState } from '../src/frame/task-gone.ts';

const tick = (ms = 0): Promise<void> => new Promise((r) => setTimeout(r, ms));
const until = async (ok: () => boolean, ms = 5000): Promise<void> => {
  for (const end = Date.now() + ms; !ok() && Date.now() < end; ) await tick(10);
};

test('a_task_page_is_the_task_with_a_row_loading_until_its_topic_answers_and_gone_after', () => {
  const s = (o: Partial<Parameters<typeof taskPageState>[0]>) => taskPageState({ key: 'local:abc', hasRow: false, topicLoaded: false, timedOut: false, ...o });
  expect(s({ hasRow: true, topicLoaded: true })).toBe('task');
  expect(s({}), 'a normal open never flashes the empty state').toBe('loading');
  expect(s({ topicLoaded: true }), 'its topic answered without it').toBe('gone');
  expect(s({ timedOut: true }), 'its computer never answered').toBe('gone');
  expect(s({ key: 'abc' }), 'no computer in the key').toBe('gone');
  expect(s({ key: 'local:' })).toBe('gone');
  expect(shortTaskId('local:0193f1c2-aaaa-bbbb')).toBe('0193f1c2');
});

let stop: (() => void) | undefined;
afterEach(() => {
  stop?.();
  stop = undefined;
  document.documentElement.removeAttribute('data-platform');
});

// the wait for a computer that never answers, cut to a moment (every other timer runs as it does)
const quick: Timers = { ...realTimers, setTimeout: (fn, ms) => realTimers.setTimeout(fn, ms === GONE_MS ? 30 : ms) };

async function openUnknown(platform: Platform, width: number): Promise<HTMLElement> {
  const home = peerId('local');
  const client = createClient({ clientId: 'c1', build: 't', home, width, timers: quick });
  const shell = createShell({ client, toaster: createToaster(), platform, home, window: window as unknown as ShellWindow });
  const root = document.createElement('div');
  document.body.append(root);
  const stopRender = shell.render(root);
  stop = () => {
    stopRender();
    shell.dispose();
    root.remove();
  };
  await tick(50);
  client.nav.navigate({ t: 'openTask', id: 'local:0badc0de-made-up' as never });
  return root;
}

for (const [name, platform, width] of [
  ['android', nullPlatform({ kind: 'android', phone: true, mobile: true }), 390],
  ['ios', nullPlatform({ kind: 'ios', phone: true, mobile: true }), 390],
  ['desktop', nullPlatform(), 1280],
] as const) {
  test(`opening_an_unknown_task_on_${name}_shows_its_short_id_why_and_a_working_way_back_not_a_blank_page`, async () => {
    const root = await openUnknown(platform, width);
    const gone = (): Element | null => root.querySelector('[data-part="shell.task.gone"]');
    await until(() => !!gone());
    expect(gone(), 'the empty state, not a blank page').not.toBeNull();
    expect(gone()?.textContent).toContain('0badc0de');
    expect(gone()?.textContent).toContain('This task isn’t here. It may be on another computer, or deleted.');
    const button = gone()?.querySelector('button');
    expect(button?.textContent).toBe(name === 'desktop' ? 'To tasks' : 'Back');
    button?.click();
    await until(() => !gone());
    expect(gone(), 'the button leaves the page').toBeNull();
  });
}
