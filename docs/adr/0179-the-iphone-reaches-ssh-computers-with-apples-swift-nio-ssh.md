# ADR-0179: The iPhone reaches SSH computers with Apple's swift-nio-ssh

- Status: accepted (owner, 2026-12-06)
- Date: 2026-12-06
- Source: owner, 2026-12-06 ("Plan the real iPhone SSH client"), after the simulator check of TestFlight build 3
  showed the iPhone app's SSH computers and *Stay connected* do nothing (hidden meanwhile by #1375, IOS-04).
  Extends ADR-0065 (§2 SSH, §4 background) and ADR-0173 (the iPhone app); supersedes ADR-0065's choice of Citadel for
  the iOS SSH client. Notifications are not here: the phone's notifications (#1372, ADR-0178) and APNs push are the
  *Android app notifications* task's (owner, 2026-12-06).

## Context

- **What the iPhone does today** (`mobile/ios/App/App/WispSshPlugin.swift`): wisp Cloud computers work; `connect`
  refuses every SSH computer (*The iPhone app has no SSH computers yet*). #1375 hides the SSH ways in, so an iPhone
  user can reach only a computer that runs wisp Cloud or pairs through it (ADR-0161).
- **Android's way** (`Tunnel.java`, `Keys.java`, `HostTrust.java`): sshj with an Ed25519 key in the Keystore, the
  host key pinned from the desktop's QR (`wisp+ssh://…?fp=SHA256:…`) or kept on first use when typed, a changed key
  refused before anything is sent, the password used once (never kept) until the phone's key is added to
  `authorized_keys`, then a local forward `127.0.0.1:port → 127.0.0.1:port` (the same port: wisp answers only its
  own Host) and the loopback token from `server.json` (ADR-0171). A foreground service keeps it up in the background.
- **iOS keeps no socket in the background**: about 30 s of background time (`beginBackgroundTask`, which #1372's
  `watchTasks` already asks for while a task is running or asking), then the app is suspended (ADR-0065 §4).
- **Citadel**, ADR-0065's pick, depends on a fork of `swift-nio-ssh` in every release: the author's own up to
  0.12.0 (`Joannis/swift-nio-ssh`), a third person's in 0.12.1 (`Wellz26/swift-nio-ssh`), and 0.12 needs iOS 17.
  Apple's `swift-nio-ssh` 0.15.3 (Apache-2.0) has what the tunnel needs (Ed25519 user keys, `password`, a host key
  validation delegate, `direct-tcpip` channels), runs on the app's iOS 15 floor, and pulls in only `apple/*` packages
  (swift-nio, swift-crypto, swift-atomics, swift-collections). Its sign-in methods are `publickey`, `password`,
  `hostbased` and `none`: no `keyboard-interactive`.

## Decision

### 1. `Tunnel.swift` on Apple's swift-nio-ssh

1. **One dependency, pinned**: `apple/swift-nio-ssh` `exactVersion` 0.15.3 as an `XCRemoteSwiftPackageReference` of
   `App.xcodeproj` (not `CapApp-SPM`, which the Capacitor CLI rewrites), `Package.resolved` committed. Not Citadel.
2. **Keys** (`Keys.swift`): one Ed25519 key per phone (`Curve25519.Signing`), private half in the Keychain,
   `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, never synced or backed up. Its OpenSSH public line is what a
   new *Copy this phone's key* gives (an SSH computer's row menu; `WispSsh.publicKey`, additive, Android too), for a
   server that takes no password.
3. **Host keys** (`HostTrust.swift`): the QR's fingerprint pinned; typed by hand, the first key is shown and kept; a
   changed key is refused in the key exchange, before any password or key is sent (*This computer's key changed*,
   with *Trust the new key* behind a confirmation, the page's existing flow).
4. **Sign-in order**: the phone's key, then the password once if the person typed one. After a password sign-in the
   phone's key is appended to `~/.ssh/authorized_keys` (one exec, as Android) and the password is dropped from
   memory. A server that offers only `keyboard-interactive` is refused with a reason that names the fix (*Copy this
   phone's key* into `authorized_keys`).
5. **The forward**: a NIO listener on `127.0.0.1:<port>` on the phone, each connection a `direct-tcpip` channel to
   `127.0.0.1:<port>` on the computer; the port and loopback token read from `~/.wisp/server.json` over an exec on
   each connect (ADR-0171). `connect` answers `Reached {kind: 'ssh', base, token}` as Android's does, and `onTunnel`
   reports `ready` / `down` the same way, so `followComputers` (`mobile/web/src/peers.ts`) needs no change.
6. **Info.plist**: `NSAppTransportSecurity.NSAllowsLocalNetworking` (plain http to the phone's own loopback) and
   `NSLocalNetworkUsageDescription` (iOS asks before the first connect to a LAN address; the words say why).
7. **Lifecycle**: tunnels live while the app is in the foreground, and on in the background for as long as iOS gives
   background time (#1372's `watchTasks`), so the page can still post a task's finish notification in that window.
   When the time ends they close; the page closes its streams and resumes from its cursors (ADR-0065 §4). Back in the
   foreground every saved SSH computer reconnects at once.

### 2. What the phone can do is read from its plugin, never from the platform

#1375 (IOS-04) reads SSH and *Stay connected* from the plugin: `NativeBridge.ssh` is true when the native plugin
lists `trustHostKey`, and *Stay connected* shows only when the plugin has `setStayConnected`. This ADR keeps that:
the iOS plugin lists `trustHostKey` (and the other SSH methods) once `Tunnel.swift` lands, and never lists
`set/getStayConnected`, because iOS has no foreground service. The page never reads `platform.kind` for either
(`tools/check` refuses that outside the kit).

### 3. Off by default until it has been through a TestFlight round

SSH computers on the iPhone sit behind Settings → Phone → *SSH computers on this iPhone* (`phone.ssh`, off by
default, D-0023), shown only where `NativeBridge.ssh` is true: the page offers SSH when both hold. Off, the iPhone's
Add computer offers wisp Cloud and the desktop's wisp Cloud code (ADR-0161), as #1375 leaves it.

## Consequences

- The iPhone gets Android's SSH computers, minus the background tunnel: a task that ends after iOS's background time
  shows when the app is opened again, until APNs push lands (the notifications task's). ntfy and chat channels work
  meanwhile.
- One new iOS dependency family, all Apple's, pinned; no forked SSH stack. We own a few hundred lines of forwarder
  and sign-in code that Citadel would have given.
- A Mac whose sshd refuses `password` (only `keyboard-interactive`) needs the phone's key copied there once; macOS's
  default sshd is checked on a real Mac before the switch goes on by default.
- No Apple portal steps and no change to ios.yml's signing: SSH needs no new entitlement.
- Not here: notifications and push, Bonjour discovery on the LAN, the QR scanner (separate items).

## Checks

| Case | Expected | Test |
|---|---|---|
| A host key changed since it was kept | refused in the key exchange, nothing sent | `mobile/ios/App/AppTests/TunnelTests.swift` `testAChangedHostKeyIsRefused` |
| A password sign-in | the phone's key added, the password not kept | `TunnelTests` `testThePasswordIsDroppedOnceTheKeyIsAdded` |
| A server with keyboard-interactive only | refused with the copy-the-key reason | `TunnelTests` `testKeyboardInteractiveOnlyIsRefusedWithTheFix` |
| The forward | reaches wisp on the computer's loopback with its token | `TunnelTests` `testTheForwardReachesWispsLoopback` (an sshd on CI's macOS runner) |
| App to the background | tunnels kept during background time, closed after it, reopened on return | `TunnelTests` `testTunnelsCloseAfterBackgroundTimeAndReopen` |
| *Copy this phone's key* | the OpenSSH line of the Keychain key | `TunnelTests` `testThePublicKeyIsTheOpenSshLine` |
| *Stay connected* on iOS | hidden: the plugin has no `setStayConnected` | `mobile/web/test/bridge.test.ts` (#1375's capability test) |
| `phone.ssh` off | no SSH way to add a computer on iPhone | `mobile/web/test/add.test.ts` `ssh_off_offers_cloud_only` |
