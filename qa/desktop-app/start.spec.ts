import fs from 'node:fs';
import path from 'node:path';
import { test, expect } from './wisp';

test('starts a server of its own, in its own folder', async ({ desktop, wisp }) => {
  await expect(desktop.getByRole('window')).toHaveCount(1, { timeout: 30_000 });
  const health = async () => (await fetch(`${wisp.url}/api/health`).catch(() => null))?.status;
  await expect.poll(health, { timeout: 30_000 }).toBe(200);
  expect(fs.existsSync(path.join(wisp.home, 'server.json'))).toBe(true);
});

test('opens on what to do', async ({ desktop }) => {
  await expect(desktop.getByText('What should get done?')).toBeVisible({ timeout: 30_000 });
});
