// Home's chunk (ADR-0105: lazy in the app, @wisp/shell loadHome) and the open task's lazy chunks (TaskView, the list,
// the side panel and the task's foot/turn extensions) loaded before each test file through solid-js lazy `.preload()`,
// as the desktop's frame waits for Home before drawing and warms the task page while idle: a test that starts the app
// or opens a task then finds them at once, and the dynamic imports aren't timed against the test's 5 s clock (compiling
// TaskView's graph takes seconds on a loaded Windows CI runner). Only in a DOM test (happy-dom): the node ones never
// start the app, and the UI graph needs a window.
import { afterAll, vi } from 'vitest';

// A chunk the app loads after the first screen (the list's row menu, ADR-0185) may still be in flight when a short test
// file ends: wait for every import the file started, or vitest tears the environment down under it and fails the run.
afterAll(() => vi.dynamicImportSettled());

const CORE_PLUGINS = new Set(['wisp.shell-list', 'wisp.shell-task']);

if (typeof window !== 'undefined') {
  const [{ loadHome, TaskView }, { pluginUis }] = await Promise.all([import('@wisp/shell'), import('../src/plugins.ts')]);
  const preload = (c: unknown): Promise<unknown> | undefined => (c as { preload?: () => Promise<unknown> } | null | undefined)?.preload?.();
  await Promise.all([
    loadHome(),
    preload(TaskView),
    // New task's Sandbox pick asks for its rest once the first screen is up (plugins/sandbox/ui/src/pick.ts): warm, it
    // resolves at once, not after a short test's environment is gone (an unhandled error on a loaded Windows runner)
    import('@wisp-plugin/sandbox-ui/pick-load'),
    ...pluginUis()
      .filter(({ def }) => def && CORE_PLUGINS.has(def.id))
      .flatMap(({ def }) => (def?.extensions ?? []).map((e) => preload(e.component))),
  ]);
}
