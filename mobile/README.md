# wisp for Android and iPhone

wisp on your phone, for your own computers. Sign in to wisp Cloud once and every computer you
added to it (from Machines on that computer) is listed; or add one over SSH (its address and your
password). Tap it and you're in that computer's wisp: start tasks, answer your agents, read the reports. The
agents keep running there when the phone sleeps. **Computers** in wisp's top bar brings you back
to the list, to switch to another one or add one.

*Computers* is the app's word for what it connects to; *Machines* stays the desktop feature that
reaches other computers over SSH (it isn't shown in the app).

The app is wisp's native one, `apps/native` in Rust (ADR-0226, ADR-0229): the same program as on the desktop and in a
browser, drawn on the phone's GPU, with no web page in it. What only the phone's own language can do is a thin shell
around it, Java here and Swift there: the Keystore and the Keychain, SSH, sign-in in a browser over the app,
notifications, the camera, scanning a code, sharing. The app asks for those by name with JSON (`apps/native/src/native.rs`)
and hears what happens there as events (`url`, `open`, `shared`, `tunnel`, `computers`). `CallsTest` checks that both
shells answer every call it makes.

```
rune.sh (in each)    builds apps/native for that phone and puts it, with Rune's own host view, where Gradle and Xcode look
android/app/src/main/java/dev/trywisp/mobile/
  MainActivity.java  the one screen; links, pressed notes and shared files come in here
  Phone.java         the line between the app and the parts below; Native.java is its Rust side
  WispSshPlugin.java the saved computers, connecting, keys, sharing out, scanning a code
  Tunnel.java        SSH (sshj), runs the script, forwards the port, reconnects (plain Java)
  Keys.java          the phone's keys: Ed25519 made here, or imported OpenSSH/PEM/PuTTY
  Capture.java       the camera app, and the microphone for dictation
  Notifications.java, Alerts.java, TunnelService.java   notes, and what keeps the app running while tasks work
ios/App/App/         the same parts in Swift (Phone.swift, WispSshPlugin.swift, SshComputers.swift, Capture.swift, …)
ios/WispTunnel/      SSH on Apple's swift-nio-ssh; `swift test` runs it against a throwaway sshd of this Mac's
web/                 the phone app before this one (@wisp/mobile, ADR-0065). Nothing ships it any more: it stays until the
                     native apps have been out for a release, then goes
```

wisp starts on an SSH computer with the desktop's own script, `plugins/machines/core/bootstrap.sh`, which both builds copy
into the app with the wisp version filled in.

## iPhone

SSH computers are off until Computers → *SSH computers on this phone* is on, and there's no *Stay connected*: iOS has no
foreground service. So a note with the app closed is a push, sent by the grid's relay (`push.rs`, sealed so only the phone
can read it, ADR-0180); a computer reached over SSH alone can only tell you while the app still runs, about half a minute
after you leave it. iOS gives no other app a way to share into wisp here: the share sheet has wisp on Android only.

No Xcode is needed to ship it: `.github/workflows/ios.yml` builds it on macOS and archives it signed on this repo's PRs. A
version bump in `mobile/package.json` on main (every wisp release makes one), or `gh workflow run ios` (optionally `-f whats_new=…`), uploads it to
TestFlight; then `store/testflight.mjs` waits for Apple's processing, adds it to the external *Early access* group (whose
public link the grid emails, ADR-0174) and submits it for beta review. With Xcode:

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
mobile/ios/rune.sh sim --debug      # or: device, all; without --debug the optimised one
open mobile/ios/App/App.xcodeproj
```

## wisp Cloud

No computer to keep on? The first screen is **Continue with GitHub** / **Continue with Google**
on `grid.trywisp.dev`: the app asks the grid for a device code and opens the browser at
`/auth/<provider>/start`, returning to `/activate?code=…&app=android`, so you sign in and Allow this
phone in one go. Your cloud computer joins the list; tap it and you're in its wisp: no SSH, no
tunnel. *Use your own wisp Grid* takes another grid's address and shows the code to allow there.

Your own computers come along: each one you added to the grid (wisp on it: Machines → *Reach this
computer from anywhere*) is listed in that account's section, under the cloud one, marked *Your computer*,
with **Open** while it's online. Each account is one section headed by its name, with *Sign out* and *Delete your
account* in its ⋮; the computers you added yourself follow (*Over SSH*), ended by *Add a wisp Cloud account*.
*Show tasks from* on the Tasks bar lists them in the same groups. The list comes from `GET /api/computers` with the device token (the
last one is kept, so the screen paints at once), and Open asks for a one-time link to that
computer (`/api/device/link` with `computer`). It holds a tunnel open to the grid, so this
reaches it from anywhere with no SSH. Over SSH (below) is folded under *Connect over SSH instead*. The app keeps a device token for it and asks the grid for a
one-time link each time it opens. Sign in to Claude Code, Codex or
GitHub there in Settings → Agents. See [grid/README.md](../grid/README.md).

## Use it over SSH

1. **Get a computer ready.** Turn on SSH there: on a Mac, System Settings → General → Sharing →
   *Remote Login*; on Linux, `openssh-server`. That's all it needs.
2. **Add it in the app:** its address (`you@its-name`, or `you@its-name:2222`) and your password
   on it. The password is used once: the app signs in with it, adds the phone's own key there
   (`@@wisp keyed`) and forgets it. Prefer a key? *Use a key instead* shows the
   `authorized_keys` command, or import one under *Keys on this phone*. With Tailscale SSH on a
   Linux computer (`sudo tailscale set --ssh`) nothing is needed: the app tries that first.
3. **Connect.** The card shows the steps (SSH, Node.js, wisp, tunnel); a computer without Node.js
   gets it in `~/.wisp/node`, and wisp comes from `npx`. Then wisp opens. Pick a coding agent there
   (Settings → Agents: opencode installs in one click).
4. **Switch:** the wisp logo or **Computers** in wisp's top bar (or Settings → Computers) goes back to the list.
   The app opens the last computer used each time it starts.

Away from home, put the
computers and the phone on [Tailscale](https://tailscale.com) and use the names it gives. Step by
step: https://trywisp.dev/guides/connect-machines-with-tailscale.html

**When wisp stops there.** SSH can stay up after wisp itself stopped on the computer (quit,
crashed). While connected, `Tunnel` asks wisp's `/api/health` every 15s. After two misses, if sshd
also refuses a channel to wisp's port, it runs the bootstrap script again, which starts wisp. The app keeps
what it last showed on screen meanwhile and says it's reconnecting.

**Notifications.** When a task finishes, asks or needs approval while the app is off screen, you get an Android
notification; tapping it opens that task. While a task works, `TunnelService` (a foreground service with a quiet
notification) keeps the app and its connections running in the background; the app takes news in there without drawing a
frame (`native.rs`, `seen_or_not`).

## Build

Needs Rust, a JDK 21 (Android Studio's bundled one works), and the Android SDK (platform 36) with its NDK
(`sdkmanager 'ndk;28.2.13676358'`).

```sh
rustup target add aarch64-linux-android x86_64-linux-android
mobile/android/rune.sh arm64-v8a --debug        # or: x86_64, all; without --debug the optimised one
cd mobile/android && ./gradlew assembleDebug testDebugUnitTest
# → app/build/outputs/apk/debug/app-debug.apk
```

Without `JAVA_HOME` set: `export JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"`. Without
`ANDROID_HOME` (Gradle then says *SDK location not found*): `export ANDROID_HOME=~/Library/Android/sdk` (macOS; Android
Studio's SDK Manager shows the path).

## Google Play

The launcher icon is wisp's logo (`docs/assets/icon.svg`) as an adaptive icon: vector layers in
`res/drawable/ic_launcher_{background,foreground,monochrome}.xml` (the last one is Android 13's
themed icon). The store art is in `store/`: `icon.png` (512×512) and `feature-graphic.png`
(1024×500), drawn from the `.svg` next to each. `node scripts/logo.mjs` writes all of these vectors.

1. **Make an upload key**, once, and keep it out of git (backed up: losing it means asking Google
   to reset it):
   ```sh
   keytool -genkeypair -keystore ~/wisp-upload.jks -alias upload -keyalg RSA -keysize 2048 -validity 10000
   ```
   and write `android/keystore.properties` (gitignored):
   ```
   storeFile=/Users/you/wisp-upload.jks
   storePassword=…
   keyAlias=upload
   keyPassword=…
   ```
2. **Build and publish in CI:** `.github/workflows/android.yml` builds a signed
   `wisp-android-<versionName>-<versionCode>.aab` on each push to main that touches the app (or
   `gh workflow run android`) and keeps it as the run's artifact. It signs with the
   `ANDROID_UPLOAD_KEYSTORE` (the `.jks`, base64) and `ANDROID_UPLOAD_KEY_PASSWORD` secrets;
   versionCode is 100 + the run number and versionName is `package.json`'s version.
   With a `PLAY_SERVICE_ACCOUNT_JSON` secret it then publishes (`scripts/play.mjs`), as npm
   releases do: only a release is published, the push that bumps `package.json`'s version (or a run
   by hand); other pushes keep the bundle as the run's artifact, so a merge doesn't start a Play review.
   A release goes to *Internal testing* and the *Alpha* closed track (`PLAY_TESTERS_TRACK`), and a
   non-prerelease version also to *Production* (or the track in the `PLAY_PROMOTE_TRACK` repo variable, e.g.
   `alpha` for closed testing while production is locked). A prerelease version (`1.0.0-alpha.1`:
   one with a `-`) is never promoted: it stays on the testing tracks. *What's new* is `whatsnew.txt` when it
   has text, else the CHANGELOG headlines about the phone app (`node scripts/play.mjs notes`).
   The key, once: in Google Cloud turn on the *Google Play Android Developer API*, make a service
   account and a JSON key for it, then in Play Console → *Users and permissions* invite its email
   with *Release to testing tracks* and *Release to production* on wisp;
   `gh secret set PLAY_SERVICE_ACCOUNT_JSON < key.json`.
3. **Or build it here:** `android/rune.sh all && cd android && ./gradlew bundleRelease -PversionCode=<n>`
   (higher than the last upload; it defaults to 1)
   → `android/app/build/outputs/bundle/release/app-release.aab`.
4. **In the Play Console** (a developer account is a one-time $25): *Create app*, name `wisp`,
   app, free. Then *Release → Testing → Internal testing → Create release*, opt in to Play App
   Signing and upload the `.aab`. Fill the store listing with `store/icon.png`,
   `store/feature-graphic.png` and 2+ phone screenshots.
5. **App content** asks for:
   - *Privacy policy:* https://trywisp.dev/privacy.html (`docs/privacy.md`).
   - *Data safety:* the app's own code collects nothing. The wisp page it shows sends
     anonymous usage stats (app info and performance, crash logs; optional, Settings → Privacy)
     and, when you send it, feedback. wisp Cloud sign-in collects email, name and user IDs for
     account management. Everything is encrypted in transit.
   - *Account deletion:* https://trywisp.dev/privacy.html#delete-your-wisp-cloud-account.
   - *Foreground service:* `specialUse` keeps the user's SSH tunnel open. Play wants a short
     video of the *Connected to …* notification.
   - *Target audience:* not for children. *App access:* reviewers need a way in, such as a wisp
     Cloud test account.
6. **Go public:** a new personal developer account has to run a closed test with 12+ testers for
   14 days before *Production* unlocks; organisation accounts can promote straight from internal
   testing.

## Test

```sh
cd mobile/android && ./gradlew testDebugUnitTest
```

`KeysTest` always runs: it makes, lists, deletes and imports keys, checks fingerprints against
`ssh-keygen -lf`, moves v1's key files into the vault once and checks the password is dropped once
the phone's key is added. `TunnelTest`'s ADR-0065 cases (a pinned fingerprint, a changed host key,
wisp stopped there, two computers at once) run against an sshd in the test's JVM (`FakeSshd`,
Apache MINA sshd, test-only). `ComputersTest` replays `mobile/web/test/fixtures/android-bridge.json`, the
recording `mobile/web`'s bridge-contract suite replays too. Three older `TunnelTest` cases need a
real sshd and wisp, so they run only when asked:

```sh
# a throwaway sshd on 127.0.0.1:2299 that accepts /tmp/wsshd/client; the script starts wisp on 4733 (and starts it
# again when startsWispAgainWhenItStops kills it). These cases were written against v1's script, which left the repo
# on 2026-11-27: run this from a checkout that has it (git worktree add --detach /tmp/wisp-v1 a7c98f73; cd there)
node -e "import('../../server/machines/bootstrap.js').then(m => process.stdout.write(m.bootstrapScript({ port: 4733, command: 'node ' + require('path').resolve('../../bin/wisp.js'), apiVersion: 'any' })))" > /tmp/wsshd/script.sh
WISP_SSH_TEST=$USER@127.0.0.1:2299 WISP_SSH_KEY=/tmp/wsshd/client \
WISP_SSH_SCRIPT=/tmp/wsshd/script.sh WISP_SSH_PORT=4733 ./gradlew testDebugUnitTest
```

That test connects, runs the script, opens the tunnel and loads wisp's page through it. It also
drops the connection and checks that it comes back, and checks that an unknown key and a
changed host key both fail with a clear message.

## Not yet

- **Closed app, deep sleep (Android).** Notifications come from the app itself, so they stop when it is swiped away (that
  also disconnects) or Android kills it, and deep Doze can delay them. Use wisp's Phone settings (ntfy / Telegram) for
  alerts that don't depend on the app.
- **Sharing into wisp on an iPhone** needs a share extension of its own.
- **Bonjour/mDNS** addresses (ADR-0065 §2.2) aren't offered yet: type the address or scan the QR.

## Keys, tokens and host keys (v2, ADR-0065 §2)

- **Keys and device tokens** are sealed with an AES-256-GCM key made in the Android Keystore
  (`KeystoreVault`, `SealedVault`): the private `wisp.vault` preferences hold only ciphertext. Ed25519
  and imported keys can't live in the Keystore itself on Android 8–12, so each is sealed with that key.
  The first v2 start moves v1's key files (`files/keys/`) in and deletes them (`Keys.moveV1`). An update from the app
  before this one keeps every computer, key and sign-in: they were never in the page.
- **Tokens are never written in the open:** `Computers` keeps a grid computer's token in the vault,
  `list()` never answers it, and only `connect`'s answer (`Reached`) carries it, per connect.
- **The password** signs in once, adds the phone's key (`@@wisp keyed`) and is dropped.
- **Host keys** are pinned when scanned from the desktop's QR code
  (`wisp+ssh://you@host:port?fp=SHA256:…&name=Studio`, `apps/native/src/pocket.rs`): another key is refused
  in the key exchange, before anything is sent. Typed by hand, the first key is kept. A changed key is
  refused with *This computer's key changed: it is now SHA256:…*; `trustHostKey({id, fingerprint})`
  keeps the new one only if it is the one shown (the app asks first).
- **Several computers at once:** each tunnel takes wisp's port on the phone when free, else any free
  port, and `connect` says which.
- **The foreground service** runs only while an SSH computer without push is connected and the
  *Stay connected* switch (`setStayConnected`, off by default) is on (`Stay`).
- **iOS**: the same calls, on Apple's swift-nio-ssh and the Keychain.
