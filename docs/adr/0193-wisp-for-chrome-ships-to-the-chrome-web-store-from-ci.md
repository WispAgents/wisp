# ADR-0193: wisp for Chrome ships to the Chrome Web Store from CI

- Status: proposed
- Date: 2026-12-08
- Source: owner, 2026-12-08: "can we update the extension (it was published with old stuff) and also make it auto in
  the CI". Follows ADR-0191 (wisp for Chrome). The first version (2.0.0) was uploaded by hand in the Developer
  Dashboard, before the popup redesign, the area fixes and the outdated-wisp message.

## Context

The store's API can't create an item, so the first upload had to be by hand; every later version can go through the
API. By hand, each update means building `apps/chrome`, raising the manifest version above the store's, zipping and
uploading in the dashboard. That's easy to forget, and the store then ships an older extension than `main`, as it does
now.

The extension needs a wisp with `wisp.browser` (ADR-0191). If the store ships it before a release has that wisp, people
see "This wisp doesn't have wisp for Chrome yet".

## Decision

1. **`chrome.yml` publishes it, called by `release.yml` after `publish`** (the GitHub release is public, so the wisp it
   needs can be installed). Beta releases don't publish it: the store has one channel, the one most people's wisp is
   on. An alpha ships as stable does. *Actions → chrome → Run workflow* runs it by hand from main, with `force` and
   `dry_run`.
2. **`tools/chrome-store.ts`** does the work through the store's **v2 API**:
   - It reads the item's status (`fetchStatus`).
   - The version it uploads is the store's newest one (published or in review) + 1 in the last part, unless the
     manifest already says more. Chrome requires a higher version on every upload. People see wisp's version as
     `version_name`.
   - It zips `apps/chrome/dist`, uploads it, and submits it for review (`publish`). A submission still in review is
     cancelled first, so the newer build is the one reviewed.
3. **It doesn't upload an unchanged build.** The script hashes the build's files, leaving out the version fields it
   writes into the manifest. Each upload is recorded as the annotated tag `chrome-v<version>` with `dist <sha256>`. If
   the digest equals the last tag's, nothing is uploaded, so a release that didn't change the extension queues no
   review.
4. **Auth is a service account**, the store API's own option (one per publisher):
   - The Chrome Web Store API is enabled in a Google Cloud project.
   - The service account's email is added in Developer Dashboard → Account.
   - Its JSON key is the `CWS_SERVICE_ACCOUNT` secret of the GitHub environment `chrome-web-store`, which deploys
     only from `main`.
   - The script signs the JWT itself with `node:crypto` (RFC 7523), so CI gets no new dependency or third-party
     action.
   - The publisher and item ids aren't secret. They're written in `chrome.yml`.
5. **The zip goes on the GitHub release too**, for people who load it unpacked or on a browser the store doesn't
   serve.

## Reaches (ADR-0040)

- CI: `release.yml` → `chrome.yml`, and by hand from Actions.
- `node tools/chrome-store.ts --dry-run` locally, which builds the zip the store would get.
- The release skill names the step.

## Consequences

- The store follows releases. Its review (hours to days) is the only delay.
- A version can't go back down, and the store refuses an upload whose version isn't higher. Raising the manifest's
  version by hand (a new major) still wins over the store's + 1.
- The key is a long-lived secret. Remove it in Google Cloud to revoke it, and the next run says so (token: HTTP 400).
  Workload identity federation would avoid the key, at the cost of more Cloud setup; that's for later.
- Changing the dashboard's visibility settings by hand stops API publishing until they're set back (the store's rule).
  The error says so.

## Edge cases (tests: `tools/test/chrome-store.test.ts`)

- Store 2.0.0, manifest 2.0.3 → 2.0.3. Equal → +1. Store ahead → store + 1. Manifest ahead (a deliberate major) → the
  manifest.
- The last part at 65535 → an error, not a wrap. A non-Chrome manifest version (`1.0.0-alpha.31`) → an error.
- The newest version is read from both the published and the submitted revisions.
- The digest ignores file order and the version fields, and changes with any file or any other manifest field.
- The JWT: RS256, the store scope, Google's token audience, one hour, verifiable with the key's public half.
