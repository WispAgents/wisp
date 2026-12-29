import { defineConfig } from 'everytest';

const isMac = process.platform === 'darwin';

export default defineConfig({
  timeout: 60_000,
  workers: 1,
  projects: [
    { name: 'hidden' },
    // Only macOS shows the windows of tests, and only when asked.
    ...(isMac ? [{ name: 'shown', use: { desktopOptions: { shown: true } } }] : []),
  ],
});
