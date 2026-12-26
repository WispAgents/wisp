# ADR-0258: The phone app says when a newer build is out

- Status: accepted
- Date: 2026-12-26
- Source: owner, 2026-12-26: "add an \"Update available\" line in the phone app that opens Play or TestFlight". Follows
  ADR-0169 (Android early access), ADR-0173 and ADR-0174 (TestFlight).

## Context

Google Play and TestFlight install updates by themselves only when that's on for wisp, and the app said nothing, so someone
could stay on an old build without knowing. A wisp release isn't the moment to say it: Play and Apple review a build first,
and a line that opens a store with nothing to install is worse than none.

## Decision

1. **The phone's side answers `newerBuild`** with `{build, url}`, or `{}` when this is the newest. The app asks as it starts
   and when it's come back to, at most once an hour. No answer says nothing.
2. **Android asks Google Play**, through Play's own library (`com.google.android.play:app-update`, a new dependency of the
   Android app, with its `core-common`). It answers for the track that person is on, once Play can install it. A build that
   isn't from Play is refused there. The app doesn't use the library's own update screens.
3. **The iPhone reads a file.** TestFlight has nothing an app can ask. `testflight-newest.yml` asks App Store Connect every
   hour for the newest build of *Early access* that is `IN_BETA_TESTING` (`mobile/store/newest.mjs`), and puts its number and the
   group's public link in `ios.json` on the `phone` prerelease of this repo. The app compares it with its `CFBundleVersion`.
   Only a `https://testflight.apple.com/` link is opened.
4. **Where it shows:** a line on Home with *Open Google Play* or *Open TestFlight*, and the same in Settings, General, Updates.
   Hiding Home's line lasts until the build after it; Settings keeps saying it.

## Consequences

- An iPhone hears of a build up to an hour after Apple lets it out.
- The iPhone app reads a public file on GitHub: GitHub sees its address, nothing about its user is sent.
- `phone` is a prerelease that is no release: it's never *Latest*, so the desktop's updater doesn't see it.
- An app on the App Store will need Apple's own lookup in place of the file.

## Edge cases

- Offline, or the file isn't there: nothing is said, and it's asked again the next time the app is come back to.
- A build in review: not said. An expired build: left out.
