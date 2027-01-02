import { test, expect } from './wisp';

test('opens on the ways in', async ({ ios }) => {
  await expect(ios.getByRole('button', { name: 'Scan a code' })).toBeVisible();
  await expect(ios.getByRole('button', { name: 'Connect to a computer over SSH' })).toBeVisible();
});

test('starts a task and reads its answer', async ({ ios, signedIn }) => {
  await ios.getByRole('textbox', { name: 'Say it in your own words' }).fill('Mend the sum TOPIC[Mended sum]');
  await ios.getByRole('button', { name: 'Send' }).tap();
  // iOS asks, over the app, when the first task starts.
  await ios.getByRole('button', { name: 'Don’t Allow' }).tap();
  await expect(ios.getByText('Fake claude finished')).toBeVisible({ timeout: 60_000 });
});
