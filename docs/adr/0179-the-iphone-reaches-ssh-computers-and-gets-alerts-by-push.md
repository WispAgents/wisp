# ADR-0179: The iPhone reaches SSH computers with Apple's swift-nio-ssh and gets alerts by push

- Status: proposed
- Date: 2026-12-06
- Source: owner, 2026-12-06 ("Plan the real iPhone SSH client and push notifications: write the ADR first"), after
  the simulator check of TestFlight build 3 showed the iPhone app's SSH computers and *Stay connected* do nothing
  (hidden meanwhile by #1375, IOS-04).
  Extends ADR-0065 (§2 SSH, §3 notifications, §4 background) and ADR-0173 (the iPhone app); supersedes ADR-0065's
  choice of Citadel for the iOS SSH client. ADR-0178 (the phone stays up while a task is watched) stays Android's.

## Context

- **What the iPhone does today** (`mobile/ios/App/App/WispSshPlugin.swift`, 265 lines): wisp Cloud computers work;
  `connect` refuses every SSH computer (*The iPhone app has no SSH computers yet*); `setStayConnected` only stores a
  boolean (iOS has no foreground service). So the Computers screen offers an SSH address that can never connect and
  a switch that does nothing, and App Review can reject non-working controls (guideline 2.1).
- **Android's way** (`Tunnel.java`, `Keys.java`, `HostTrust.java`, `TunnelService.java`): sshj with an Ed25519 key in
  the Keystore, the host key pinned from the desktop's QR (`wisp+ssh://…?fp=SHA256:…`) or kept on first use when
  typed, a changed key refused before anything is sent, password once (never kept) until the phone's key is added
  to `authorized_keys`, then a local forward `127.0.0.1:port → 127.0.0.1:port` (same port: wisp answers only its own
  Host) and the loopback token from `server.json` (ADR-0171). A foreground service keeps it up in the background.
- **iOS keeps no socket in the background** (ADR-0065 §4: closed within about 30 s). An SSH computer can only tell a
  closed iPhone app something through push.
- **Push is half built.** The relay is on the grid (`apps/grid/src/push.rs`, `push/providers.rs`: APNs token auth,
  ES256, `apns-collapse-id`, a fixed *A task needs you* fallback, 410 → gone); `wisp.push` seals each note with HPKE
  (X25519 / HKDF-SHA256 / ChaCha20-Poly1305, info `wisp push v1`) and verifies `push.answer`. Missing: the phone's
  side on both platforms (`registerPush` is a seam in `packages/shell/src/platform/native-seams.ts` that no native
  side implements, and nothing in the page runs `push.pair`), the Notification Service Extension, and the APNs key on
  the grid. The relay's `register` takes a grid device token (`grid:device`): push needs a wisp Cloud sign-in.
- **Citadel**, ADR-0065's pick, depends on a fork of `swift-nio-ssh` in every release: the author's own up to
  0.12.0 (`Joannis/swift-nio-ssh`), a third person's in 0.12.1 (`Wellz26/swift-nio-ssh`), and 0.12 needs iOS 17.
  Apple's `swift-nio-ssh` 0.15.3 (Apache-2.0) has what the tunnel needs (Ed25519 user keys, `password`, a host key
  validation delegate, `direct-tcpip` channels) and pulls in only `apple/*` packages (swift-nio, swift-crypto,
  swift-atomics, swift-collections). It has no `keyboard-interactive`.
- **HPKE on iOS**: CryptoKit has `HPKE` (with `Curve25519_SHA256_ChachaPoly`) from iOS 17. The app targets iOS 15
  today (`IPHONEOS_DEPLOYMENT_TARGET = 15.0`).

## Decision

### 1. SSH computers: `Tunnel.swift` on Apple's swift-nio-ssh

1. **One dependency, pinned**: `apple/swift-nio-ssh` `exactVersion` 0.15.3 as an `XCRemoteSwiftPackageReference` of
   `App.xcodeproj` (not `CapApp-SPM`, which the Capacitor CLI rewrites), `Package.resolved` committed. Not Citadel.
2. **Keys** (`Keys.swift`): one Ed25519 key per phone (`Curve25519.Signing`), private half in the Keychain,
   `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, never synced or backed up; its OpenSSH public line is what a
   new *Copy this phone's key* gives (an SSH computer's row menu; `WispSsh.publicKey`, additive, Android too), for a
   server that takes no password.
3. **Host keys** (`HostTrust.swift`): the QR's fingerprint pinned; typed by hand, the first key is shown and kept; a
   changed key is refused in the key exchange, before any password or key is sent (*This computer's key changed*,
   with *Trust the new key* behind a confirmation, the page's existing flow).
4. **Sign-in order**: the phone's key, then the password once if the person typed one. After a password sign-in the
   phone's key is appended to `~/.ssh/authorized_keys` (one exec, as Android) and the password is dropped from
   memory. A server that offers only `keyboard-interactive` is refused with a reason that names the fix (*Copy this
   phone's key* into `authorized_keys`), since swift-nio-ssh has no keyboard-interactive.
5. **The forward**: a NIO listener on `127.0.0.1:<port>` on the phone, each connection a `direct-tcpip` channel to
   `127.0.0.1:<port>` on the computer; the port and loopback token read from `~/.wisp/server.json` over an exec each
   connect (ADR-0171). `connect` answers `Reached {kind: 'ssh', base, token}` as Android's does, and `onTunnel`
   reports `ready` / `down` the same way, so `followComputers` (`mobile/web/src/peers.ts`) needs no change.
6. **Info.plist**: `NSAppTransportSecurity.NSAllowsLocalNetworking` (plain http to the phone's own loopback) and
   `NSLocalNetworkUsageDescription` (iOS asks before the first connect to a LAN address; the words say why).
7. **Lifecycle**: tunnels live while the app is in the foreground. On background the app asks for its ~30 s
   (`beginBackgroundTask`) so a write in flight lands, then closes them; the page already closes its streams and
   resumes from its cursors (ADR-0065 §4). Back in the foreground every saved SSH computer reconnects at once.

### 2. What the phone can do is read from its plugin, never from the platform

#1375 (IOS-04) hides SSH and *Stay connected* on the iPhone by capability: `NativeBridge.ssh` is true when the native
plugin lists `trustHostKey`, and *Stay connected* shows only when the plugin has `setStayConnected`. This ADR keeps
that: the iOS plugin lists `trustHostKey` (and the other SSH methods) once `Tunnel.swift` lands, and never lists
`set/getStayConnected`, because iOS has no foreground service. The page never reads `platform.kind` for either
(`tools/check` refuses that outside the kit). Alerts from a closed iPhone app come from push only.

### 3. Push on the iPhone

1. **The page pairs, on both platforms** (`mobile/web/src/push.ts`, new): when a computer is live and this phone has
   a handle, it runs `push.pair {handle, publicKey, platform, device}` on that wisp once and keeps `push: true` on the
   saved computer (the native list already merges it); Forget and Sign out run `push.unpair`. The ask for
   notifications comes in context, the first time a task is started from the phone (ADR-0065 §3), never at launch.
2. **`registerPush` on iOS**: the system prompt, `registerForRemoteNotifications`, the APNs token as hex, `POST
   {grid}/api/push/register` with the account's device token, and an X25519 key (`Curve25519.KeyAgreement`) made
   once and kept in a Keychain access group shared with the extension. Answers `{handle, publicKey, platform: 'ios'}`,
   `'denied'`, or `'unsupported'` (no wisp Cloud account: the page offers *Get alerts with a free wisp Cloud account*).
3. **A Notification Service Extension** (`WispNotify`, bundle `dev.trywisp.mobile.notify`): opens the note with
   CryptoKit HPKE (`Curve25519_SHA256_ChachaPoly`, info `wisp push v1`) using the shared key, sets title, body,
   `threadIdentifier` = the task, the badge (need-you count) and the target. If it can't open the note in time the
   relay's *A task needs you* shows, never plaintext from elsewhere.
4. **Actions**: a tap opens the task. A question's choices (at most 3) and *Reply* (`UNTextInputNotificationAction`)
   send `push.answer` through the computer: a cloud computer in the background over the grid; an SSH computer's
   actions open the app (`.foreground`), since its tunnel isn't up in the background.
5. **The deployment target goes to iOS 17** (CryptoKit HPKE; no second crypto library).
6. **The grid** gets an APNs auth key (`push.apns`: `GRID_APNS_KEY`, keyId, teamId, topic `dev.trywisp.mobile`,
   `sandbox: false` for TestFlight and App Store builds). Debug builds from Xcode get sandbox tokens, which the
   production gateway refuses (`BadDeviceToken`, already never read as gone): they're tested against a local grid
   with `sandbox: true`.
7. **ios.yml** signs two targets: the app (its App ID gains Push Notifications and the keychain group; a new App
   Store profile) and the extension (its own App ID and profile), both from secrets as today.

### 4. Off by default until it has been through a TestFlight round

SSH computers on the iPhone sit behind Settings → Phone → *SSH computers on this iPhone* (`phone.ssh`, off by
default, D-0023), shown only where `NativeBridge.ssh` is true: the page offers SSH when both hold. Off, the iPhone's
Add computer offers wisp Cloud and the desktop's wisp Cloud code (ADR-0161), as #1375 leaves it. Push needs no switch: the system's own permission is the switch.

## Consequences

- The iPhone gets Android's SSH computers, minus the background tunnel: a task that ends while the app is closed is
  told by push, and only with a wisp Cloud account (the relay's registration needs one). Without one, an SSH-only
  iPhone hears nothing while closed; ntfy and chat channels still work.
- One new iOS dependency family, all Apple's, pinned; no forked SSH stack. We own ~400 lines of forwarder and auth
  glue that Citadel would have given.
- iPhones still on iOS 15 or 16 can no longer install new builds (iOS 17 is from 2023; the share is checked in App
  Store Connect's analytics before the switch).
- Android's FCM client is still missing (it needs the owner's Firebase project); the page's pairing (§3.1) serves it
  the day it lands.
- Owner steps, all free with the paid developer account: an APNs key (Certificates, Identifiers & Profiles → Keys),
  Push Notifications on the `dev.trywisp.mobile` App ID, the `dev.trywisp.mobile.notify` App ID, two App Store
  profiles, the grid secret. Agents prepare each; the owner makes the key.
- Not here: Bonjour discovery on the LAN, the QR scanner (separate items), a Mac Catalyst build.

## Checks

| Case | Expected | Test |
|---|---|---|
| A host key changed since it was kept | refused in the key exchange, nothing sent | `mobile/ios/App/AppTests/TunnelTests.swift` `testAChangedHostKeyIsRefused` |
| A password sign-in | the phone's key added, the password not kept | `TunnelTests` `testThePasswordIsDroppedOnceTheKeyIsAdded` |
| A server with keyboard-interactive only | refused with the copy-the-key reason | `TunnelTests` `testKeyboardInteractiveOnlyIsRefusedWithTheFix` |
| The forward | reaches wisp on the computer's loopback with its token | `TunnelTests` `testTheForwardReachesWispsLoopback` (sshd in a test container on CI's macOS runner) |
| App to the background | tunnels closed after the grace, reopened on return | `TunnelTests` `testTunnelsCloseInTheBackgroundAndReopen` |
| *Stay connected* on iOS | hidden: the plugin has no `setStayConnected` | `mobile/web/test/bridge.test.ts` (#1375's capability test) |
| A note sealed by `wisp-push-core` | opens in the extension to the same title, body, target | golden `test/goldens/push/note-v1.json`; `NotifyTests` `testAGoldenNoteOpens`; `plugins/push/host/tests/push.rs` writes it |
| A note for another key or info | not opened; the fallback shows | `NotifyTests` `testANoteForAnotherKeyShowsTheFallback` |
| A live computer and a handle | `push.pair` once; Forget → `push.unpair` | `mobile/web/test/push.test.ts` `pairs_once_per_computer`, `forget_unpairs` |
| No wisp Cloud account | `registerPush` → `unsupported`, the offer shown | `push.test.ts` `no_account_offers_cloud_for_alerts` |
| A choice on an SSH computer's note | opens the app, then answers once | `NotifyTests` `testAnSshChoiceOpensTheApp`; `push.rs` `a_notification_answer_lands_once` |
| `phone.ssh` off | no SSH way to add a computer on iPhone | `mobile/web/test/add.test.ts` `ssh_off_offers_cloud_only` |
| *Copy this phone's key* | the OpenSSH line of the Keychain key | `TunnelTests` `testThePublicKeyIsTheOpenSshLine` |
