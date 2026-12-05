# ADR-0169: Android early access adds the address to a Play testers group and emails the link

- Status: proposed
- Date: 2026-12-05
- Source: the owner asked for a way to get the phone apps from inside wisp, without the site (a Home tip, Settings and
  a dialog), with "iOS waitlist, Android get early access", and "user adds email, we add them, we send them the link"
  automated (2026-12-05). They picked dialog C of `design/mockups/phone-waitlist.html`.

## Context

The Android app is on Google Play's internal testing track, which takes Play Console email lists only: a person edits
them in the Console. A closed testing track also takes Google Groups (the Play Developer API's `edits.testers` takes
`googleGroups` only). Play lets a tester in when their Google account is on the track's testers list. No API adds one address to Play.
A Google Group on a Google Workspace or Cloud Identity domain can be edited through the Cloud Identity Groups API,
and a service account that is a Manager of the group can do it with no domain-wide delegation. A consumer
`@googlegroups.com` group has no API.

The grid had no email sender (sign-in codes go through `mail`, which is SES-only and optional).

## Decision

1. **The grid owns early access** (`apps/grid/src/early_access.rs`), configured by `grid.json`'s `earlyAccess`:
   `android {optInUrl, group, serviceAccountFile | GRID_EARLY_ACCESS_SERVICE_ACCOUNT, api}` and
   `mail {provider: resend | mailgun | ses, from, apiKeyFile | GRID_EARLY_ACCESS_MAIL_KEY, region, accessKeyId, api}`,
   `sendPerHour` (30). With no `earlyAccess`, nothing changes: the address is on the list and the operator adds it.
2. **A request for Android** (`POST /api/waitlist`, `platform: android | both`) is kept in `app_access` (pending →
   added → sent), then: the service account's token (`google_sa.rs`, the JWT flow FCM push already used, now shared),
   `groups:lookup` of the group, `memberships` create with the address as a MEMBER (409, already in, counts as added),
   then one email with the opt-in link (Resend `POST /emails`, Mailgun `POST /v3/<domain>/messages`, or SES's raw message). The answer adds
   `access: added | requested` and, when added, `link`. iPhone stays a list: no access, no link, no email.
3. **Abuse limits**, because anyone can type a stranger's address: each address is emailed at most once; at most
   `sendPerHour` emails an hour, the rest wait for the sweep; the answer is the same for a new and a known address.
4. **A sweep every 10 minutes** retries what waits (Google or the mail provider down, or the hour's cap), up to 6
   attempts per address, and `wisp-grid waitlist` lists each address's state and last error.
5. **In wisp** (grid-client): `grid-client.phoneApp` (read: what was asked, and the signed-in account's address to
   offer) and `grid-client.phoneAppJoin {email, platform}` post to wisp's own grid (`https://grid.trywisp.dev`,
   `WISP_PHONE_APP_GRID` for a test grid), whatever grid this wisp is signed in to. What was asked is kept in
   grid-client's `phone-app` doc and on Settings → Cloud's row, so it shows on every client. The dialog shows the
   Play link as a button and a QR code at once. Settings → General → Phone app opens it; the Home card is off by
   default (`grid-client.phoneApp`, D-0023).

## Consequences

- Reaches: the dialog in every wisp frontend (desktop, web, phone), both commands over MCP and the CLI, the site's
  form (trywisp.dev/app.html#phone), and the grid operator's `wisp-grid waitlist` report.
- New external services on the grid: Google Cloud Identity and Mailgun (or Resend or SES), each only for the address asked for
  (docs/privacy.md). No new Rust dependency: `rsa` and `reqwest` were already in the grid.
- The address must be a Google account for Play to match it; the guide and the email say to open the link with it.
- Early access is the closed testing track (Alpha), with the group as its testers; internal testing stays for the
  team. Each release goes to both tracks, and a closed track's first release waits for Google's review.
- A new personal Play account needs 12 testers opted in to a closed test for 14 days before production: the early
  access testers are those.
- Edge cases, each with a test: added then emailed once, again answered alike with no second email; a group that is
  down answers `requested` and the sweep adds and emails it later; the hour's cap holds the rest; 409 counts as
  added; attempts stop after 6; the app keeps `added` over a later `requested` and keeps only https links.
