import { test, expect } from './wisp';

test('starts a server of its own', async ({ desktop, wisp, request }) => {
  await expect(desktop.getByRole('window')).toHaveCount(1, { timeout: 30_000 });
  const health = async () => (await request.get(`${wisp.url}/api/health`).catch(() => null))?.status();
  await expect.poll(health, { timeout: 30_000 }).toBe(200);
});

test('opens on what to do', async ({ desktop }) => {
  await expect(desktop.getByText('What should get done?')).toBeVisible({ timeout: 30_000 });
});
