import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test as base, expect } from 'everytest';

/** A wisp of its own: its data, what the window remembers, and its port. */
export type Wisp = { url: string; home: string; env: Record<string, string> };

export const test = base.extend<{ wisp: Wisp }>({
  wisp: async ({}, use, info) => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wisp-app-'));
    const at = (name: string) => path.join(root, name);
    for (const name of ['home', 'window']) fs.mkdirSync(at(name));
    const port = String(5000 + info.workerIndex);
    await use({
      url: `http://127.0.0.1:${port}`,
      home: at('home'),
      env: {
        WISP_HOME: at('home'), WISP_NATIVE_HOME: at('window'), WISP_PORT: port,
        // A test is no user, and stays on the version it was given.
        DO_NOT_TRACK: '1', WISP_TELEMETRY: '0', WISP_UPDATE_CHECK: '0',
      },
    });
    fs.rmSync(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 });
  },
  desktopOptions: async ({ desktopOptions, wisp }, use) => {
    await use({ ...desktopOptions, app: process.env.WISP_APP, env: wisp.env });
  },
});
export { expect };
