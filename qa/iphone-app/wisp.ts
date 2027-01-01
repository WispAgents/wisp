import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { test as base, expect } from 'everytest';

/** The app, on this Mac's wisp over SSH. */
export const test = base.extend<{ signedIn: void }>({
  signedIn: async ({ ios }, use) => {
    // A phone keeps its key when the app goes: each test begins as a stranger.
    fs.rmSync(process.env.WISP_KEYS!, { force: true });
    await ios.getByRole('button', { name: 'Connect to a computer over SSH' }).tap();
    await ios.getByRole('textbox', { name: 'Its address' }).fill(process.env.WISP_SSH!);
    await ios.getByRole('textbox', { name: 'What to call it' }).fill('Studio');
    await ios.getByRole('button', { name: 'Connect', exact: true }).tap();
    await expect(ios.getByText("Studio doesn't know this phone yet")).toBeVisible();
    await ios.getByRole('button', { name: "Copy this phone's key" }).tap();
    const copied = () => execFileSync('xcrun', ['simctl', 'pbpaste', 'booted'], { encoding: 'utf8' });
    await expect.poll(copied).toContain('ssh-ed25519 ');
    fs.writeFileSync(process.env.WISP_KEYS!, `${copied().trim()}\n`);
    await ios.getByRole('button', { name: 'Try again' }).tap();
    // The first time, this downloads wisp to the Mac and starts it.
    await expect(ios.getByRole('textbox', { name: 'Say it in your own words' })).toBeVisible({ timeout: 120_000 });
    await use();
  },
});
export { expect };
