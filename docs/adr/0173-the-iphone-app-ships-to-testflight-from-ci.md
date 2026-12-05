# ADR-0173: The iPhone app ships to TestFlight from CI

- Status: proposed
- Date: 2026-12-05
- Source: owner, 2026-12-05 ("we want the iOS app to be in TestFlight", then "finish everything from Mac app to iOS
  TestFlight"), lifting the 2026-11-16 "ignore iOS" (plan §3) once the Apple Developer account was paid. ADR-0065's
  build step 10 (the iPhone app) and plan item 15 (ios.yml). Extends ADR-0065.

## Context

The phone app's page (`mobile/web`, `@wisp/mobile`) and the shell's iPhone look (`packages/shell/src/platform/ios.ts`)
were built for both phones, but only Android had a native app. The page reaches computers through the `WispSsh`
Capacitor plugin (`mobile/web/src/bridge.ts`): `list`, `saveComputer`, `forgetComputer`, `connect`, `disconnect`,
`trustHostKey`, `setStayConnected`, `leave`, the SecureStore seams (`secureGet`/`secureSet`/`secureRemove`),
`openExternal` and `share`. Android's side is ~3,500 lines of Java, most of it SSH (sshj tunnels, keys, host trust, a
foreground service). No machine here has Xcode, so the iPhone app can only be built on CI's macOS runners.

## Decision

- **`mobile/ios` is a Capacitor 8 app** (`@capacitor/ios` 8.5.3, pinned exactly like `@capacitor/android`; Swift
  Package Manager, no CocoaPods), bundle id `dev.trywisp.mobile` as on Android, iOS 15+, iPhone and iPad. The page is
  the same `mobile/www` build (`npm run sync:ios`).
- **Its native side is one Swift plugin, `WispSsh`** (`mobile/ios/App/App/WispSshPlugin.swift`), registered by the
  app's `ViewController` (a `CAPBridgeViewController`). It reaches **wisp Cloud computers** (grid) only: the list in
  `UserDefaults`, each device token in the Keychain (`token/<id>`, this device only, never in a backup), handed to the
  page only in `connect`'s answer, as `Computers.java` does (ADR-0065 §2). The SecureStore is the Keychain too.
  `openExternal` is Safari (the shell's iPhone platform uses it, falling back to `window.open`), `share` the system
  share sheet.
- **No SSH on the iPhone yet.** `connect` refuses an SSH computer with a reason the page shows ("reaches computers
  through wisp Cloud for now"), `trustHostKey` refuses, and a saved SSH entry is kept untouched for a later build.
  An SSH client on iOS is a dependency (and an ADR) of its own.
- **`.github/workflows/ios.yml`** builds it on `macos-15` with the newest Xcode 26. This repo's own PRs archive it
  signed (proving signing before main); a fork's PR has no secrets and builds for the simulator. On main (a push
  touching the app or what it's built from, or by hand) it archives with the Apple Distribution certificate and the
  "wisp iOS App Store" profile (both secrets, imported into a keychain of the run's own and deleted after), exports an
  `app-store-connect` ipa, and uploads it with `xcrun altool` and the App Store Connect API key the Mac app notarizes
  with (Developer role). Nothing goes to App Review from CI.
- **Versions:** `CFBundleShortVersionString` is `mobile/package.json`'s version without its prerelease part (Apple
  takes numbers only: `1.0.0-alpha.28` → `1.0.0`); `CFBundleVersion` is the run number.
- **Export compliance:** `ITSAppUsesNonExemptEncryption` is false (HTTPS and the Keychain only), so each build is
  testable without a question in App Store Connect.
- **The App Store Connect record** is "wisp agents" (the name "wisp" is taken), SKU `wisp-ios`; the home-screen name
  is still "wisp" (`CFBundleDisplayName`).
- **Reaches (ADR-0040):** the iPhone itself; the grid's device sign-in (`/activate?app=ios`) is the same as Android's.

## Edge cases (each a test where it runs off the phone)

- The shell's iPhone platform opens links through `WispSsh.openExternal`, and still opens the tab when the plugin
  refuses or isn't there (`packages/shell/test/platform.test.ts`
  `the_iphone_app_opens_a_link_in_safari_through_its_plugin_and_a_tab_without_it`).
- A saved computer never carries its token: `saveComputer` moves it into the Keychain before the list is written, and
  `list` answers no token, as on Android (Swift, checked on the device: there is no Xcode off CI to run a test).
- A run without the signing secrets doesn't fail: it builds for the simulator and says why nothing was archived.

## Consequences

- Internal TestFlight testers (the team) get every main build that touches the app. External testers need Apple's beta
  review and a privacy policy URL; App Store release needs Sign in with Apple offered on the iPhone (guideline 4.8,
  ADR-0172) and account deletion revoking the Apple token.
- Follow-ups: hide *Connect over SSH* on the iPhone until it has SSH; push (APNs) through `registerPush`; *Continue with
  Apple* in the iPhone's sign-in once the grid has it on (ADR-0172); the QR scanner (`scanCode`).
