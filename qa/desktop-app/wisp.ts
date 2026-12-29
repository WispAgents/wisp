import { test as base, expect } from 'everytest';

/** A wisp of its own: its data, what the window remembers, and its port. */
export type Wisp = { url: string; env: Record<string, string> };

export const test = base.extend<{ wisp: Wisp }>({
  wisp: async ({}, use, info) => {
    const root = `${process.env.WISP_TESTS}/${info.project.name}-${info.line}-${info.retry}`;
    // The server lives on when its window closes, so the next test may not ask on the same port.
    const port = String(5100 + 10 * info.line + 2 * info.retry + (info.project.name === 'shown' ? 1 : 0));
    await use({
      url: `http://127.0.0.1:${port}`,
      env: {
        WISP_HOME: `${root}/home`, WISP_NATIVE_HOME: `${root}/window`, WISP_PORT: port,
        // A test is no user, and stays on the version it was given.
        DO_NOT_TRACK: '1', WISP_TELEMETRY: '0', WISP_UPDATE_CHECK: '0',
      },
    });
  },
  desktopOptions: async ({ wisp }, use, info) => {
    await use({ app: process.env.WISP_APP!, env: wisp.env, ...(info.project.name === 'shown' && { shown: true }) });
  },
});
export { expect };
