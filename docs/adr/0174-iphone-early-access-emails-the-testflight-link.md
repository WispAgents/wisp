# ADR-0174: iPhone early access emails the TestFlight public link

- Status: proposed
- Date: 2026-12-06
- Source: owner, 2026-12-06 ("match what we did for Android so getting the iOS app is similar to Android"), once the
  iPhone app was on TestFlight (ADR-0173). Supersedes ADR-0169's "the iPhone stays a list"; everything else in
  ADR-0169 stands.

## Context

ADR-0169 made Android early access automatic: the grid answers `access: added`, emails the Play opt-in link once, and
the app shows it with a QR code. The iPhone had only a waitlist ("one email when it's out"). The iPhone app is now on
TestFlight, whose **public link** lets anyone join without being added by hand, which is the iPhone's `SelfJoin`.

## Decision

- **grid.json `earlyAccess.ios.testflightUrl`** turns it on: a `https://testflight.apple.com/join/<code>` link (any
  other value refuses to start iPhone early access, with the reason in the log; Android is untouched). It shares
  `earlyAccess.mail` and `sendPerHour` with Android.
- **Its own table, `ios_access`** (grid migration 27, the same columns and states as `app_access`: pending → added →
  sent). `EarlyAccess` takes a `Phone` (`Android` / `Ios`) that picks the table and the email; the code is one.
- **The waitlist answer** keeps Android's top-level `access` / `link` (older clients) and adds `ios: {access, link?}`
  for `platform` `ios` or `both`. Without a TestFlight link the iPhone is only on the list, as before.
- **Everyone already on the iPhone list gets it:** each iPhone sweep takes the waitlist's `ios`/`both` addresses into
  `ios_access` as pending, so they are emailed the link within the hourly cap, once ever per address.
- **The email:** get TestFlight from the App Store, open the link on the iPhone, tap *Accept*, then *Install*.
- **In wisp** (Settings → General → Phone app, Home's card): the iPhone row is Android's: *Request early access*, then
  *In early access* with *Open in TestFlight* and a QR code, or *Requested* until the link is set. `PhoneApp` gains
  `iosAccess`, `iosLink`, `iosQr`; `ios` still means "asked". Only `https://testflight.apple.com/` links are shown.
- **The site** says *Request early access* for both phones and shows each phone's link it got.
- **Reaches (ADR-0040):** the site, wisp's Settings and Home, the `grid-client.phoneAppJoin` MCP tool, email.

## Edge cases (each a test)

- Only a TestFlight public link is taken, and the email names TestFlight then the link
  (`the_iphone_takes_only_a_testflight_public_link_and_its_email_says_testflight_then_the_link`).
- The iPhone sweep takes in the waitlist and emails each the link within the hour's cap
  (`the_iphone_sweep_takes_in_the_waitlist_and_emails_each_the_testflight_link_within_the_hours_cap`).
- Asking for both emails each phone its own steps, once (`apps/grid/tests/phone_early_access.rs`
  `asking_for_the_iphone_emails_the_testflight_link_once_and_both_phones_get_their_own_steps`).
- The app shows the link with its QR only for a TestFlight link, and a grid without it keeps the request
  (`plugins/grid-client/host/src/phone.rs`
  `the_iphones_testflight_link_lands_with_its_qr_and_a_grid_without_it_keeps_the_list`).

## Consequences

- External TestFlight testers need Apple's Beta App Review of the first build in the external group; the link is set
  in grid.json only once it is approved. At most 10,000 external testers per app (Apple's cap).
