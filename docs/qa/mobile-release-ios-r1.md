# Phone app release QA, iPhone round 1: first run of the native app (2026-12-06)

Review only. No product code changed. This is the first run of the real iPhone app. Until now iOS was only checked as
the "iOS look" in desktop WebKit.

- **Build:** worktree `wisp-ios-qa`, detached at `origin/main` `5a4db437` (release 1.0.0-alpha.30). Built as in
  `ios.yml`: `npm ci`, then `cd mobile && npm ci && npm run sync:ios`, then `xcodebuild … -sdk iphonesimulator`.
  Xcode 27.2 was used through `DEVELOPER_DIR`.
- **Devices:**
  - iPhone 17 (`D53A1AF0…`, 402×874 css, iOS 27.2): the main device.
  - iPhone 17e (`4E8A738B…`, 390×844): signed out.
  - iPhone 18 Pro Max (`FC1ED2EC…`, 440×956): signed out.
  - The iPhone 18 Pro (`AAA1D1A0…`) belongs to another session. I didn't touch it.
- **Account:** signed in to wisp Cloud as `m0xoo` through the app's device code. I approved the code from the Mac's
  Chrome.
- **Working files:** `/tmp/iosqa/`. Screenshots are in `docs/qa/mobile-release/ios-r1/` (not for git).

**How I drove it.** Xcode 27 here has no Simulator.app GUI, so there are no pointer taps, rotation or gestures. I drove
the WKWebView in two ways:

- I added a small script to the **installed** bundle's `public/index.html` (not the worktree). It long-polls a local
  server and runs DOM actions such as `click()`, pointer events and value setting. It also records
  `performance.now()` marks.
- I took screenshots with `simctl io`.

Native gestures (edge swipe, sheet drag, long-press, pull to refresh, rubber band) are therefore **not tested**. See
*Not tested*.

**What main ships doesn't boot (IOS-01).** To test anything past launch, I made a local build with the one-line fix
(`SceneDelegate.swift`: `ViewController()`) and reverted it right after each build. Every result after IOS-01 comes
from that build. PR **#1368** carries the same fix and is open, not merged.

I also signed the build ad hoc (`CODE_SIGN_IDENTITY=-`), because a build with `CODE_SIGNING_ALLOWED=NO` can't sign in.
See the dev note.

## Verdict

**Not ready. Score 42/100.** There are 2 blockers and 4 majors.

1. **IOS-01 (blocker):** the app as built from main opens on a blank white screen forever. TestFlight build 3 is the
   same (another session's notes say "build 3 in review is blank"). The fix is PR #1368: merge it, then cut a new
   build.
2. **IOS-02 (blocker):** every text field is under 16 px, so iOS zooms the whole app to 1.14× on focus, and it stays
   zoomed. On New task, Cancel goes under the status bar and Send is half off screen. The rest of the session stays
   zoomed until you pinch out. `maximum-scale=1` fixes it (verified live).
3. **IOS-03 (major):** the keyboard doesn't resize the page. WebKit scrolls the whole document up 396 px, so the
   header and transcript disappear, and an empty band sits between the composer and the keyboard.
4. **IOS-04 (major):** iPhone offers *Add a computer you already run wisp on*, which is SSH. The computer it adds can
   never connect, and a *Stay connected* switch for SSH (default on) shows under it.
5. **IOS-05 (major):** there's no Sign in with Apple, but Google sign-in is offered. That is a likely App Review
   rejection (guideline 4.8). It's a known open question (`cloud.ts:19`). Another session's build has an Apple button,
   so it may be in progress.
6. **IOS-06 (major):** no notifications on iPhone. Settings → Notifications says *Not supported here*. Android posts
   finish and question notices.

What works well once it boots:

- Sign-in to the cloud list took 1.4 s after returning to the app.
- Send → task page took 47 ms. Stop → *Stopped* took 795 ms.
- The Changes sheet has a grabber, and the diff loaded in ≤ 2 s.
- All 17 Settings pages open and come back.
- Dark mode follows the system live.
- The 326-row list scrolls at a p95 of 28 ms with no blank rows.

## Findings

### IOS-01 · blocker · ios · The app from main opens on a blank white screen

- **Steps:** build main as `ios.yml` does → install → open.
- **Expected:** Computers, with *Continue with GitHub* / *Google*, within about 2 s.
- **Actual:**
  - A white screen that never changes (watched for more than 30 s; `01-first-open-*.png`, `02-diag.png`).
  - `Capacitor.Plugins` holds only `CapacitorHttp, Console, WebView, CapacitorCookies, SystemBars`. **`WispSsh` is
    missing.** `#app` has 0 children.
  - There is no JS error and no rejection. Capacitor iOS never calls back for an unregistered plugin, so
    `bootPhone`'s `await bridge.list()` (`mobile/web/src/boot.ts:94`) waits forever. `void main()` shows nothing.
- **Cause:** `mobile/ios/App/App/SceneDelegate.swift:11` builds its own window with a plain
  `CAPBridgeViewController()`. That throws away the storyboard's `ViewController`, which is the only place
  `WispSshPlugin` is registered (`ViewController.swift:7`).
  - Verified: with `ViewController()` there, the app boots (`03-fresh-3.png`) and the console shows
    `To Native -> WispSsh list`.
- **Status:** PR **#1368** (`fix/ios-register-wispssh`) is open and not merged. TestFlight needs a new build after it.
- **Also:**
  - A failed native call at boot should end in a visible error, not a blank screen. For example, `bridge.list()`
    could get a timeout, or `main()` could catch and render an error.
  - Add a launch smoke test for the iOS build: boot it and check that `#app` has children.

### IOS-02 · blocker · ios · Focusing any text field zooms the whole app, and it stays zoomed

- **Steps:** Tasks → New task (the composer focuses itself).
- **Expected:** scale 1; the header, field and Send stay in place.
- **Actual:**
  - `visualViewport.scale` = **1.1418** and `innerWidth` 352 (device 402) as soon as the field focuses.
    - Cancel is above the status bar.
    - The **Launch/Send button is half off the right edge** (`09-new-task.png`).
  - After blur the scale **stays 1.1418** (`10-after-blur.png`). The task page that opens after Send is zoomed too:
    the header is gone, the right edge is cut, and there's no tab bar (`11-task-sent.png`).
  - A normal user is stuck until they pinch out, which most won't know to do.
  - Field sizes: composer textarea **14 px**, Changes commit message **12.5 px**. iOS zooms any field under 16 px.
- **Area:**
  - `mobile/web/index.html`: the viewport `meta` has no `maximum-scale`.
  - `packages/ui/src/css/platform/ios.css:1123-1140` (`[data-kit=input]` / `[data-kit=textarea]`) and the composer
    textarea.
- **Fix, verified live:** set the viewport to `…, initial-scale=1, maximum-scale=1, …` on iOS. The scale went back to 1
  at once, and the next focus stayed at 1 with `innerWidth` 402 (`12-followup-focus-maxscale.png`). WKWebView honours
  `maximum-scale`. Alternatively, use 16 px for fields on `data-platform=ios`.

### IOS-03 · major · ios · The keyboard doesn't resize the layout: the header and transcript scroll away, and a gap shows under the composer

- **Steps:** a task page, light theme → tap *Follow up…* (with IOS-02 fixed).
- **Expected:** the page shrinks to the space above the keyboard. The header stays, the composer sits on the keyboard,
  and the transcript stays visible above it.
- **Actual** (`12-followup-focus-maxscale.png`):
  - `document.documentElement.clientHeight` stays **874**. `visualViewport` is 478 high at `offsetTop` 396, and
    `scrollY` is **396**. WebKit pans the whole document.
  - The task header and transcript are off screen. The screen above the composer is blank.
  - The composer sits at 335–428 of a 478 px view, so about 50 px of empty page shows between it and the keyboard's
    accessory bar.
  - `data-keyboard` is never set on iOS. `followKeyboard` only runs when `wispAndroid` exists (`main.tsx:117`).
- **Area:** `interactive-widget=resizes-content` isn't supported by iOS WebKit. Android has native resize. iOS needs
  one of these:
  - `@capacitor/keyboard` with `resize: 'native'` (or `'body'`), which also allows `hideFormAccessoryBar` (the ⌃ ⌄ ✓
    bar is shown today).
  - Size the app root from `visualViewport` `resize`/`scroll` and reset `scrollY` to 0.
- The Android white-band fixes (R4-04 / R5-01) don't apply here.

### IOS-04 · major · ios · iPhone offers SSH computers that can never connect, and an SSH "Stay connected" switch

- **Steps:** signed out: *Add a computer you already run wisp on*, or Computers **+**. Enter `iosqa@10.0.0.9` → Add.
- **Expected:** on iPhone only wisp Cloud is offered. SSH isn't shown, or it's shown as "coming soon" and not
  actionable.
- **Actual** (`04-add-computer.png`, `05-ssh-added.png`):
  - The *CONNECT OVER SSH* form accepts the address, and *Added 10.0.0.9* appears.
  - The row is then *Offline · The iPhone app reaches computers through wisp Cloud for now…* forever. The message
    comes from `WispSshPlugin.swift` `connect`.
  - An **IN THE BACKGROUND → Stay connected** switch shows, **on**: *SSH computers stay connected with wisp closed…*.
    iOS has no foreground service, so it does nothing.
  - Remove from this phone works.
- **Area:**
  - The onboarding link and **+** in `mobile/web/src/ui/` (the Computers view and Add computer sheet).
  - The Stay-connected row.
  - Gate them on the platform: `look === 'ios'`, or better, a native capability flag (`canSsh`) that the iOS plugin
    reports as false.

### IOS-05 · major · ios (App Review) · No Sign in with Apple while Google is offered

- **Actual:** the signed-out Computers screen offers *Continue with GitHub* and *Continue with Google* only
  (`03-fresh-3.png`).
- **Risk:** App Store guideline 4.8 requires Sign in with Apple when an app offers third-party sign-in such as Google.
  Expect a rejection when the app goes to App Review.
- **Area:** `mobile/web/src/cloud.ts:19-24`. The comment says Apple joins *"before the iOS app ships"*, once the grid
  has an Apple provider. Another session's simulator build (bundle `index-BdeMORmE.js`, built into `/tmp/wisp-ios-dd`
  at 12:51) shows *Continue with Apple*, so this may be in progress. It isn't on main.

### IOS-06 · major · ios vs android · No notifications on iPhone

- **Steps:** Settings → Notifications.
- **Actual:** *Notifications on this phone · Not supported here*, with the switch disabled
  (`20-settings-notifications.png`). Android posts *Watching N tasks* and the answer when a task finishes (R4-05). The
  iPhone gets nothing, in the foreground or the background.
- **Area:**
  - `packages/shell/src/platform/ios.ts`: no `LocalNotifications`.
  - `mobile/web/src/boot.ts:88`: `exposePlugins` only wires the Android plugins.
  - `mobile/ios`: no notification plugin and no APNs. `apps/grid/src/push.rs` already knows `"ios"`.
- At minimum, use local notifications for a finished task or a question while the app is in the foreground or
  suspended.

### IOS-07 · minor · ios · Sign-in leaves the app for full Safari, and you come back by hand

- **Steps:** Continue with GitHub.
- **Actual:**
  - The Safari **app** opens (`07-signin-github.png`). After Allow, nothing brings wisp back: the user must tap
    *◀ wisp* in the status bar or switch apps.
  - Once back, it lands quickly: *Signed in as m0xoo* about 0.5 s after return, and the Tasks list at 1.4 s
    (`08-after-allow.png`).
  - Android uses an in-app Custom Tab that closes itself (R1-14).
- **Area:**
  - iOS has no `WispSsh.openInApp`, so `iosPlatform` falls back to `openExternal`
    (`packages/shell/src/platform/ios.ts`).
  - `Info.plist` has no `CFBundleURLTypes`.
  - Use `ASWebAuthenticationSession` (or `SFSafariViewController`) with a callback scheme, and add `closeInApp`.

### IOS-08 · minor · ios · Launch: a placeholder splash, a black first launch, and about 1.2 s of native start

- **Placeholder splash:** `Assets.xcassets/Splash.imageset` is Capacitor's stock splash, a small blue "X" on white,
  not wisp's (`/tmp/iosqa/splash.png`). The launch screen shows it.
- **First launch after install:** in light theme the screen is **black** for about 1.6 s, then the light page
  (`03-fresh-1.png` → `03-fresh-3.png`). Later launches show a white splash.
- **Native start:** launch → WebView navigation start is about **1.17–1.27 s** of the 1.31–1.44 s cold start. Android's
  whole TotalTime is 1.04–1.11 s.
- **Area:** `mobile/ios/App/App/Base.lproj/LaunchScreen.storyboard` and `Splash.imageset`. Use wisp's mark on
  `systemBackground`, and give the bridge view controller's view and the WKWebView a background colour so the first
  frames aren't black.

### IOS-09 · minor · ios · New task's composer takes 670 ms to appear

- **Steps:** Tasks → the New task button (`phone.tasks.new`). Measure until the textarea is visible and focused.
- **Actual:** **670 ms**. Android r5: the composer was focused 25 ms after the tap. Part of it is the zoom from IOS-02.
  Re-measure once that's fixed.
- **Area:** the New task view's mount and focus path on iOS (`sheetFirstFocus` / held page).

### IOS-10 · polish · ios · Page headers aren't consistent

- **Crew:** the action icons sit **beside** the large title on a plain white page (`16-tab-Crew.png`).
- **Tasks and Computers:** the icons are in a bar **above** the large title (`08-after-allow.png`,
  `16-tab-Computers.png`).
- **Computers and onboarding:** a **white** status-bar strip sits over the grey grouped page (`05-ssh-added.png`).
  Tasks has none, because its page is white.
- **Expected (HIG):** one nav-bar pattern: actions trailing in the nav bar, and the large title below it. The bar
  takes the page's background.

### IOS-11 · polish · ios · The Stop alert's destructive button isn't iOS-style

- **Actual:** *Stop Claude Code?* is a centred alert, but **Stop** is a filled red rectangle that runs into the
  alert's bottom-right corner (`14-stop-dialog.png`).
- **Expected:** iOS alerts show two text buttons split by a hairline, with the destructive one in red text.

### IOS-12 · polish · ios · Small layout details

- **Changes sheet:** the tab strip (*Changes 1 · PR · Shell · Preview · Thread*) has a left margin but runs to the
  right edge (`24-dark-changes.png`).
- **Count badge:** the *All projects* count (*18* / *19*) sits below the label's baseline (`08-after-allow.png`).
- **Focus ring:** after the You menu closed, the avatar button showed a focus ring clipped by the header
  (`18-settings.png`, first copy). This was seen after a script click, so confirm it on a real tap.

### Dev note (not a product bug): a CI-style simulator build can't sign in

`ios.yml`'s fork path and these QA instructions build with `CODE_SIGNING_ALLOWED=NO`. That app has no Keychain
entitlement, so after Allow the sign-in fails with *"Couldn't seal it: A required entitlement is not present"*, and the
sheet shows *This phone can't keep your sign-in safely*. Build simulator copies for QA with `CODE_SIGN_IDENTITY=-`
(ad hoc), which works.

## Passed (measured, iPhone 17, the patched build)

| What | Number | Android r5 |
|---|---|---|
| Cold start, signed in (launch → first render) | **1314 / 1401 / 1440 ms** | 1037–1113 ms |
| Of that, navigation start → first render | 139–171 ms | – |
| Fresh install, first launch → first render | 17e **4.9 s**, 18 Pro Max **8.9 s** (just-booted simulators); iPhone 17 onboarding on screen by 3.2 s | – |
| Resume from background (launch → first frame) | **265 / 309 ms** (visible at 204 / 242 ms) | 160–266 ms |
| Allow in the browser → back in the app → cloud Tasks list | about **0.5 s** to *Signed in as m0xoo*, **1.4 s** to the list (18 tasks) | – |
| New task → composer focused | **670 ms** (IOS-09) | 25 ms |
| Send → task page / *working* | **47 ms / 129 ms** | < 1 s |
| Turn 0 *say hi* → answer | **37 s**, $0.22 (cloud harness start, the accepted R4-03 class) | 1m 4s |
| Follow-up Send → *working* | **53 ms** | – |
| First live step (*Ran 1 command · Wait 60 seconds*) | at 37 s, streamed live | 39 s |
| Stop → *Stopped · Partly done* | **795 ms** | ≤ 0.8 s |
| Task → Tasks (header back) | **133 ms** | – |
| Changes chip → sheet / *Reading…* / diff | **34 ms / 317 ms / ≤ 2 s** | 1 s / 3 s |
| Scroll, Mac list *Done 326* (programmatic, 40 and 120 px/frame) | p50 **17 ms**, p95 **27 / 28 ms**, max 188 / 34 ms. A row was under the list's centre in 501/501 and 189/189 samples | max long task 199 ms |

**Screens** (iPhone 17, light, then dark):

- **Onboarding:** wisp Cloud is offered first. Computers is the start screen.
- **Device-code sheet:** shows the code (*BSDL-BQDS*, *LTJX-XQFD*), *Open GitHub again*, *Copy code* and *Cancel*.
  The grid page named the device *"iPhone (wisp app)"*.
- **Tabs:** Tasks, Crew (empty state), My Stuff (empty state) and Computers (cloud + Mac via the grid). None had
  sideways scroll.
- **Settings:** all 17 pages open with no sideways scroll, and Back returns to Settings each time: General, Chat,
  Notifications, Chat apps, Agents, Connectors, Auto, Memory, Usage, Machines, Cloud, This computer, Plugins, Privacy,
  Updates, Diagnostics, Setup. *‹ Tasks* closes Settings.
- **Menus:** the You menu, the task **⋯** menu (Ship it, Mark done, Rerun, This task, Show, Keep and copy, Save for
  later, Archive, Delete task) and the computer **⋯** menu (Show its tasks, Rename, Remove from this phone) look
  iOS-like. Archive gave an Undo toast and moved to the next task.
- **Dark mode:** switching the system appearance while the app was open switched it live, with white status-bar text.
  The list, Computers, the task page and the Changes sheet look right (`21`–`24`).
- **Small and large:** at 390×844 (17e) and 440×956 (18 Pro Max), onboarding has no sideways scroll or clipping in
  light or dark (`26`, `28`, `29`).
- **Safe areas:** the status bar, Dynamic Island and home indicator are clear on every screen (except when zoomed,
  IOS-02).

**Compared with Android r5** (works there, not on iPhone, besides SSH):

- Notifications (IOS-06).
- In-app sign-in that closes itself (IOS-07).
- Keyboard resize (IOS-03).
- The R5-02/R5-03 class items weren't re-checked here, since they are in the shared web code.

## Not tested, and why

- **Rotation / landscape:** this Xcode 27.2 has no Simulator.app, and `simctl` can't rotate.
- **Real touch gestures:** edge-swipe back, sheet swipe-down, long-press menus, pull to refresh, rubber-band overscroll
  and tap highlight / ghost clicks. My input was DOM events from a script. The Changes sheet does show a grabber.
- **Keyboard typing and the accessory bar's buttons:** text was set by script. The software keyboard and its ⌃ ⌄ ✓
  bar did show on focus.
- **Background notifications and badges:** not supported (IOS-06).
- **The TestFlight build on a real iPhone:** the owner checks that. Per IOS-01, build 3 should be blank.
- **Crew add/remove:** done in r5 on Android with the same web code. Skipped to keep the cloud crew empty.
- **Sign-in on the 17e and 18 Pro Max:** kept signed out, to avoid more device sessions on the account.

## State left behind

- **iPhone 17 (`D53A1AF0…`):**
  - Booted, light appearance.
  - The patched QA build is installed and **signed in as m0xoo**.
  - Its installed `index.html` carries the QA agent script. It polls `127.0.0.1:8765`, which is now stopped, so it
    does nothing.
  - The defaults key `WebKitDebugLogsPageMessagesToSystemConsoleEnabled` is set for `dev.trywisp.mobile`.
- **iPhone 17e and 18 Pro Max:** the patched build is installed, signed out, and the simulators are shut down. The
  18 Pro Max was left in dark appearance.
- **Grid account:** two device approvals named *iPhone (wisp app)*.
  - The first (code BSDL-BQDS) was allowed, but the unsigned build couldn't keep its token. It may show as a device
    on the account page; revoke it there.
  - The second is the live session on the iPhone 17.
- **Cloud box:**
  - Task *IOSQA r1: say hi…* (`01a24b2d6116…`): 2 turns, the second stopped. **Archived.**
  - No files written.
  - Settings → This computer on the cloud box reads **"Disk almost full: 115 MB free"**. It's unrelated to the app,
    but worth a look on the grid host.
- **Worktree:**
  - `mobile/ios/App/App/SceneDelegate.swift` was reverted after each build. `git status` shows only
    `docs/qa/mobile-release/` and the build's `…/xcshareddata/swiftpm/`, both untracked and not added.
  - `mobile/www` and `ios/App/App/public` are rebuilt from main.
- **Build outputs:** my builds are in `/tmp/wisp-iosqa-r1-dd`. `/tmp/wisp-ios-dd` is shared with another session,
  which overwrote it at 12:51; I left it as it is.
- **Processes:** the QA server (:8765) and the log stream are stopped.
- **Screenshots:** `docs/qa/mobile-release/ios-r1/*.png` (40 files), not for git.
