import { defineConfig } from 'everytest';

export default defineConfig({
  timeout: 240_000,
  expect: { timeout: 30_000 },
  workers: 1,
  use: { iosOptions: { app: process.env.WISP_APP! }, screenshot: 'on', video: 'on' },
});
