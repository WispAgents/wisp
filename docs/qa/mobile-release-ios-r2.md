# Phone app release QA, iPhone round 2: PR #1375 fixes, real touch, Android smoke (2026-12-06)

Review only. No product code changed, nothing committed.

- **Build:** worktree `wisp-ios-fix`, branch `fix/ios-release-r1` = PR #1375 at `6379049b`. `npm ci`, `cd mobile && npm ci
  && npm run sync:ios`, `xcodebuild … -configuration Debug -sdk iphonesimulator … CODE_SIGN_IDENTITY=- build` into
  `/tmp/wisp-iosqa-r2-dd`. Android: `cd mobile && npm run build` → `app-debug.apk` from the same branch.
- **Devices:** iPhone 17 (`D53A1AF0…`, signed in as m0xoo, main device), iPhone 17e (`4E8A738B…`), iPhone 18 Pro Max
  (`FC1ED2EC…`), all iOS 27.2. iPhone 18 Pro (another session's) untouched. Android: `emulator-5554`.
- **Baseline for A/B:** round 1's build of main `5a4db437` (+ the #1368 one-liner), still in `/tmp/wisp-iosqa-r1-dd`.
- **Screenshots/videos:** `docs/qa/mobile-release/ios-r2/` (not for git). Working files: `/tmp/iosqa2/`.

**How I drove it: real touch this time.** Xcode 27.2 has no Simulator.app (its GUI is now `DeviceHub.app`), and there
is no idb/applesimutils. I built a tiny **XCUITest driver** outside the repo (`/tmp/iosqa2/drv`, a UI-testing bundle
with no host app that drives `XCUIApplication(bundleIdentifier: "dev.trywisp.mobile")`), run with
`xcodebuild test-without-building`, taking commands over a local HTTP queue. It gives real synthesized touches: tap,
drag with velocity, long-press, `typeText` on the real software keyboard, `XCUIDevice.orientation` (rotation), Home,
and taps on SpringBoard (the notification permission alert, banners, Notification Center). Round 1's in-page agent
script was kept only for measuring (DOM state, `performance.now()` marks).

## Verdict

**Not ready. Score 66/100** (r1: 42). The two blockers are fixed and the zoom/keyboard/alerts/headers are right with
real touch. Four majors remain:

1. **IOS-13 (major):** no edge-swipe Back on iPhone. It's behind Settings → Animations (off by default), and in my run
   it didn't fire with Animations on either.
2. **IOS-14 (major, regression):** cold start is ~1.1 s slower than main's build on the same simulator. Launch →
   web view navigation takes 2.36–2.65 s, against 1.24–1.58 s.
3. **IOS-15 (major, IOS-06 left open):** once wisp is in the background, a finished task never notifies. WebKit
   suspends the page about 3 s after Home, even with the `wisp.watch` background task.
4. **IOS-16 (major):** Send while the cloud computer is unreachable shows *Claude Code is working* with a ticking
   timer for 5+ minutes. The task is never created, and the Tasks screen shows no offline state.

Android regression smoke: **no blocker.** Every native call the bridge makes is listed by Android's PluginHeaders, and
nothing was refused with *not in this app*.

## IOS-01..12: verification (real touch, iPhone 17 unless noted)

| # | Claimed | Result | Evidence |
|---|---|---|---|
| IOS-01 blank screen | #1368 | **verified** | Every launch rendered; nav → first render 123–179 ms |
| IOS-02 field zoom | fixed | **verified** | Real tap on New task: `visualViewport.scale` **1**, `innerWidth` **402**; Cancel/Send in place (`03-newtask-kbd.png`). Same on the follow-up field (`21-followup-kbd.png`). Field font is still 14 px, so the fix rests on `maximum-scale=1` alone |
| IOS-03 keyboard pans | fixed | **verified** | With the real keyboard up: `innerHeight` **478**, `scrollY` **0**, header kept, composer sits on the accessory bar (`03`). A white strip shows between the grey sheet and the accessory bar (polish, IOS-21) |
| IOS-04 SSH on iPhone | fixed | **verified** | Computers **+** → *Add another account* (Apple/GitHub/Google/own Grid). No SSH text, no *Stay connected* anywhere (`10-computers-plus.png`) |
| IOS-05 Apple sign-in | #1370 | **verified (UI)** | *Continue with Apple* first, on onboarding (18 Pro Max `46-18pm-now.png`) and in *Add another account*. Sign-in itself not run |
| IOS-06 notifications | stopgap | **partly** | Permission: real tap on the switch → iOS prompt → **Allow** tapped on SpringBoard → *On · while wisp is open or just closed…* (`38`, `39`). App open on another page: finish shows the in-app toast *"… is ready · Open"* (`f-19` / `g-13` crops, not kept). Tap a delivered note → opens that task (`41-banner.png` → `42-tapped-note.png`). **Background: nothing posts** (IOS-15) |
| IOS-07 sign-in in app | fixed | **not re-tested** | Devices stayed signed in or signed out on purpose (no new device sessions) |
| IOS-08 black launch | fixed, cause found | **partly** | Clean device (18 Pro Max, dark): wisp's mark from launch, about 3 s, then the page (`45-18pm-first-launch-dark.mp4`). On the 17 and 17e the launch image is **still rejected**: `Estimated size (29900800) is over limit (25000000)`, then `rejected due to the app being denylisted`. This survives uninstall and a `CFBundleVersion` bump to 902, so the first launch is black for about 2 s (`44-17e-first-launch-b902.mp4`). Those two simulators had run the old 2732² splash. See callout |
| IOS-09 New task 670 ms | no change needed | **verified** | Real tap → textarea focused **179 ms** from touchstart. That includes XCUITest's own touch duration; the composer was on screen at once |
| IOS-10 headers | fixed | **verified** | Crew: icons in the bar row above the large title (`12-crew.png`). Computers' status strip is grey (`01-launch.png`). The task page still has a white strip (IOS-21) |
| IOS-11 Stop alert | fixed | **verified** | Real tap Stop: two text buttons with a hairline. Stop `rgb(205,43,49)` on transparent, 135×44 each (`07-stop-alert.png`). Stop → *Stopped · Partly done* |
| IOS-12 small layout | 2 of 3 | **partly** | Count pill digits centred (`02-tasks.png`). Changes tab-strip inset **not re-checked**: no reachable task had changes, and the Show menu offered only *Thread*. Focus ring: not seen with real taps |

## New findings

### IOS-13 · major · ios · No edge-swipe Back

- **Steps:**
  1. Open a task.
  2. With a real drag, swipe from x=4 to x=330 at 700 pt/s.
- **Expected:** the page follows the finger and goes back to Tasks, as on every iOS app.
- **Actual:**
  - Nothing happens (`08-edgeswipe.png`). The touches reach the page: `touchstart 6,450` … `touchend 330,455`.
  - No `wisp-back` event is sent.
  - `wireBackGesture` binds the kit's edge swipe only when `shell.motion.pages` is on. That is Settings → General →
    Animations, off by default (D-0023).
  - I then turned Animations on (with a real tap) and relaunched the app. The swipe still sent **no** `wisp-back`
    (0 events). I turned the setting back off afterwards.
- **Area:**
  - `packages/shell/src/frame/back-gesture-wire.ts:27-35`: `bindEdgeBack` is only bound under `motion() === true`.
  - `packages/ui/src/gestures/bind-edge.ts`.
  - iOS needs edge-swipe Back always on. Only the slide animation should follow the setting.
  - Also check why it stayed unbound with the setting on. The setting may be read from the computer while the phone
    expects its own, or the lazy `import()` may never load.

### IOS-14 · major · ios · regression · Cold start is ~1.1 s slower than main's build

- **Measure:**
  - `simctl launch` → `performance.timeOrigin` (navigation start), app already installed.
  - 3–4 runs per build.
  - The QA driver was stopped during these runs.

| Device | PR #1375 | main 5a4db437 (r1 build) |
|---|---|---|
| iPhone 18 Pro Max | **2 359 / 2 436 / 2 562 ms** | 1 244 / 1 386 / 1 527 / 1 577 ms |
| iPhone 17 | **2 370 / 2 459 / 2 470 / 2 652 ms** | (r1: 1.17–1.27 s) |
| iPhone 17e | — | 1 225 / 1 280 ms |

- **What the log shows** (18 Pro Max):
  - In both builds, the app's own work is about the same: from the scene to `WebPageProxy::loadRequest` is
    about 0.1 s.
  - The difference is a **1.33 s gap after the process is `running-active` and before its first log line.**
  - CoreSimulatorBridge *Beginning launch* → `loadRequest`: **1.76–1.96 s** (PR) vs **0.50–0.54 s** (main).
- **Area:**
  - It happens before `main` gets going, so look at dyld and process start.
  - Native files changed vs `5a4db437`: `SceneDelegate.swift`, `ViewController.swift`, `WispSshPlugin.swift`
    (`NotificationsPlugin`, `UserNotifications`), and the launch storyboard/asset.
  - Bisect those four. The web part is unchanged: nav → first render is 123–179 ms in both.
  - Note: on main the launch image was denylisted, so iOS skipped the launch screen. Rule out "the system now waits on a
    launch snapshot" first.

### IOS-15 · major · ios · A task that finishes after you leave wisp never notifies (IOS-06's "or just closed")

- **Steps:**
  1. Turn notifications on.
  2. Send a follow-up on a task.
  3. Press Home 14 s later.
  4. The task finishes in the background (about 15 s later).
- **Expected:** a banner *"… is ready"*. This is what Settings promises: *"while wisp is open or just closed"*.
- **Actual:**
  - No banner, no badge, Notification Center empty (`40-notif-center.png`; 26 screenshots at 2.5 s steps, all the
    same).
  - The system log shows the cause:
    - `wisp.watch` background task created at 13:58:04.72.
    - At 13:58:05.01, WebKit sends `PrepareToSuspend` to the WebContent process.
    - At 13:58:07.68 it logs `WebProcessProxy::didChangeThrottleState(Suspended)`.
  - The page's JS, and its sync socket, stop about 3 s after Home, whatever background time the app holds.
  - On return to wisp, the stale note is posted (`LocalNotifications.schedule` at 13:57:22) and shown over the very
    task it's about.
- **Area:** `WispSshPlugin.swift:175-205` (`watchTasks` / `beginBackgroundTask`). The app's background task doesn't
  stop WebKit from suspending the WebContent process. A real fix is APNs from the grid (`push.rs` knows `"ios"`). Until
  then, change the Settings copy to *"while wisp is open"*. Also, don't post a note for a task that is open on return.

### IOS-16 · major · ios+android (shared) · Send while the cloud computer is unreachable pretends to work

- **Context:** m0xoo's cloud box crash-looped on the grid for about 15 min (from at least 12:45 UTC; see *Left
  behind*). The phone's Computers screen showed **Offline**.
- **Steps:**
  1. Tasks (still showing the last list).
  2. New task → *IOSQA r2: reply with just the word hi* → Send.
- **Actual:**
  - The task page opened at once: *Claude Code is working · 8s … 4m 53s · 0 actions*, with Stop enabled
    (`05-task.png`).
  - The task was **never** in the list (`09-list-after.png`) and never reached the box.
  - Tasks had no offline banner.
  - Later, tapping the Tasks tab gave only a toast, *"Open a computer first: its tasks show here once it connects"*,
    and stayed on My Stuff (`14-you-menu.png`).
- **Expected:** say so before or at once after Send. For example *"Your cloud wisp is waking up / offline: this sends
  when it's back"*, then keep the task queued. Or refuse with a reason. Never show a ticking "working" timer for a
  task the computer never got.
- **Area:** the New task send path's optimistic patch in shell-home / runtime client. The run timer needs the server's
  ack. The list view needs the computer's connection state.

### IOS-17 · minor · ios · Dragging the sheet's grabber doesn't move the sheet

- **Steps:** open *Add another account*, then drag down from the grabber (y 440–448 pt).
- **Actual:**
  - The sheet stays open, three times in a row.
  - A drag from the title row (y 452 and 520) closes it.
  - A drag from the body (y 600, on a button) doesn't.
  - The grabber is a `<button data-kit="sheet-handle">` 5 pt tall. `bindGrabber` treats a press that moved past 10 px as
    "not a tap" and does nothing.
  - In landscape, drags from the grabber and the title stayed open twice, then closed once.
- **Expected:** the grabber is the first place a user drags. Any downward drag starting there or in non-scrolling
  content should follow the finger.
- **Area:** `packages/ui/src/controls/phone.tsx:586-620` (`bindGrabber`) and `gestures/bind-vertical.ts` (sheet
  drag: "controls keep their touches").

### IOS-18 · minor · ios · Long-press on a task row selects text in the context menu

- **Steps:** long-press a row for 0.8 s (real press).
- **Actual:**
  - The menu opens (Open, Changes, Review PRs, Shell, Rerun…, Fork…, … Delete task).
  - The same press also selects menu text: blue handles around *Shell / Rerun…*, and `getSelection()` = `"Shell\n\nRerun…"`
    (`48-longpress.png`).
  - Menu items have `-webkit-user-select: text`.
- **Area:** the kit's menu items, and the press-and-hold path: `user-select: none` / `-webkit-touch-callout: none` on
  menus and rows.

### IOS-19 · minor · ios (likely shared) · A tap outside the You menu also opens the row under it

- **Steps:**
  1. Tasks → You (avatar) menu open.
  2. Tap at (30, 600) on a task row to dismiss.
- **Actual:** the menu closes **and** that task opens (*Scheduled vs Needs you*, then *Slow loading of long tasks*).
  Reproduced 2 of 3 times. A tap on empty space only dismissed.
- **Expected:** the dismissing tap is swallowed, as with iOS menus.
- **Area:** the kit's popover/menu outside-click handling.

### IOS-20 · polish · ios · Agent picker stays open after choosing an agent

- **Steps:** New task → tap the agent title → Agent → tap *Claude Code*.
- **Actual:** a checkmark moves, and the sheet stays until × (`19-after-pick.png`).
- **Expected:** iOS pickers return on selection, unless the model step follows.

### IOS-21 · polish · ios · White strips the grouped grey doesn't cover

- **Task page:** the status-bar strip is white above the translucent grey task bar (`rgba(249,249,249,.94)`, starting at
  y=62) (`05-task.png`). This is the same class as IOS-10, which fixed it on Computers only.
- **Landscape:** the grey header stops at the safe-area insets, so white gutters show left and right (`31`,
  `32-landscape-list.png`).
- **New task with keyboard:** a white band between the grey sheet and the keyboard's accessory bar (`03`).

## Sweep (real touch): what works

- **Flow on the Mac computer:**
  1. Computers → *Mokhless-MacBook-Pro* → Tasks → New task.
  2. Agent picker → Claude Code.
  3. Type on the real keyboard → Send. Answer *hi* in 32 s.
  4. Follow-up: bubble at 120 ms. The 300-word answer arrived.
  5. Second follow-up → Stop → alert → *Stopped · Partly done*.
  6. Back: 116 ms.
- **Interactions:** Thread sheet; task ⋯ menu; pull to refresh (spinner on a real pull, `47-pull.png`); long-press menu;
  You menu → Settings → General / Notifications → Back.
- **Rotation (real, `XCUIDevice.orientation`):**
  - Task page and list in landscape: no sideways overflow (`docOverflow 0`), Dynamic Island inset respected, header
    collapses to an inline title, projects chip to its icon (`29`–`32`).
  - Back to portrait restores the large title.
- **Dark mode live:** list, You menu, Settings, Notifications (`33`, `34`, `36`, `37`).
- **18 Pro Max (440×956, dark), signed out:** onboarding with Apple first, no clipping (`46-18pm-now.png`). The 17e's
  signed-out screen was only seen during launch tests.

## Notifications (item 3)

| Case | Result |
|---|---|
| Permission via the app's switch → system prompt → Allow (real SpringBoard tap) | ✓ |
| Finish while wisp is open on another page | ✓ in-app toast *"<task> is ready · Open"*; no system note (by design: `focused()`) |
| Finish after Home (inside and outside ~30 s) | ✗ nothing (IOS-15) |
| A posted note (through the app's `LocalNotifications.schedule`, with the app's own target shape), app in background | ✓ banner *IOSQA r2 tap test* (`41`) |
| Tap that banner | ✓ wisp opens on that task (`42`) |
| `simctl push` | not needed. The local path above exercises the same `didReceive` → `WispSsh open` |

## Android regression smoke (item 4)

The PR's APK was installed over the existing one (`adb install -r`, data kept).

| Check | Result |
|---|---|
| Cold start (`am start -W`, TotalTime) | 1 962 ms (first, after install) then **1 039 / 1 193 ms** (r5: 1.04–1.11 s) |
| Resume (HOT) | 273 / 413 ms |
| Bridge gate | Every `WispSsh` method `bridge.ts` calls (`connect, disconnect, forgetComputer, leave, list, saveComputer, setStayConnected, trustHostKey`) is in Android's PluginHeaders. Live calls over WebView DevTools: `getStayConnected` ok, `list` ok, `LocalNotifications.checkPermissions` ok. **No "not in this app"** |
| Computers **+** → Add computer | ✓ *Scan from your computer* + *Connect over SSH instead* form (`a03-add.png`) |
| SSH computer's *Stay connected* | ✓ present, on (`a02-cold.png`) |
| Notifications still post (string tag) | ✓ `schedule({id:"cloudqa:iosqa-r2-test"})` → `NotificationRecord … tag=cloudqa:iosqa-r2-test channel=tasks`; `removeDelivered` cleared it |
| Cloud list, task send + answer | **not tested.** See callout below |

> **The emulator isn't signed in to m0xoo's wisp Cloud any more.** It now holds *Test Cloud* (`http://127.0.0.1:4611`,
> offline, Current) and *Mac over SSH*, both put there by another session. Signing in goes through GitHub's password
> page in a Custom Tab, which I don't fill. I left the state as I found it, apart from the APK update.

## Numbers (item 5)

| | r1 | r2 |
|---|---|---|
| Cold start, launch → navigation start | 1.17–1.27 s | **2.36–2.65 s** (IOS-14) |
| Navigation → first render | ~0.13 s | 0.12–0.18 s |
| Resume, `visible` → second frame | — | 45 / 92 / 118 ms |
| New task: touch → composer focused | 670 ms (zoomed) | 179 ms |
| Send (follow-up): touch → bubble on screen | — | 120 ms |
| Back: touch → list | — | 116 ms |
| List fling (2 real flings, 3 s of frames) | — | 174 frames, p50 17.0 ms, p95 20.0 ms, max 43 ms, 0 over 50 ms |
| Keyboard up: `innerHeight` / `scrollY` / zoom | 874 / 396 / 1.14 | **478 / 0 / 1** |

## Not tested, and why

- **Sign-in flows (IOS-05 Apple, IOS-07 in-app sheet).** I didn't create new device sessions on the account.
- **Changes tab-strip inset (IOS-12).** No task with file changes was reachable.
- **Android cloud list and a cloud task.** The emulator is not signed in (see above).
- **The cloud box for the iPhone stream test.** It was crash-looping at the time, so the stream / answer / Stop runs
  went to the Mac computer instead.
- **Real-iPhone background time and APNs:** the simulator only.

## Left behind

- **iPhone 17:**
  - Booted, light, PR build installed (with round 1's measuring script injected into its bundle; it polls
    127.0.0.1:8765, now stopped).
  - Signed in as m0xoo.
  - Notifications permission is **granted** at the iOS level. The app's switch is back to **off**.
  - Settings → Animations is back to **off**.
  - The XCUITest runner app (`Driver-Runner`, bundle `qa.wisp.driver.xctrunner`) is installed. Remove it with
    `xcrun simctl uninstall D53A1AF0… qa.wisp.driver.xctrunner`.
- **iPhone 17e / 18 Pro Max:**
  - Shut down, signed out.
  - The 17e has the PR build with `CFBundleVersion 902`, re-signed ad hoc, in `/tmp/iosqa2/bump`.
  - On the 18 Pro Max I installed main's build last for the A/B, then put the bumped PR build back. That earlier
    install has probably denylisted its launch image now, like the others.
- **Android emulator:**
  - The PR's debug APK is installed over the previous one.
  - The DevTools forward was removed.
  - One test note was posted and cleared.
- **wisp tasks:**
  - *IOSQA r2: reply with just the word hi…* on Mokhless-MacBook-Pro (`01a24b6813b8…`, 5 turns, one stopped):
    **archived**.
  - The cloud "task" from IOS-16 never existed on the server.
- **Grid** (read-only look over SSH):
  - The `wisp-grid-user` image was rebuilt at 12:20 UTC (wisp `1.0.0-alpha.30`).
  - m0xoo's box `wisp-u-127508ffabc86b75` restarted every ~25–90 s with no container output until about 13:00 UTC, while
    the grid home said *Waking up* (the grid itself restarted several times; Apple sign-in appeared in its banner).
  - The box was `Up 34 minutes` at 14:33 local. I changed nothing there.
- **Worktree:** `git status` shows only `docs/qa/mobile-release/` and the build's `…/xcshareddata/swiftpm/`, both
  untracked. Build outputs are in `/tmp/wisp-iosqa-r2-dd`, the driver is in `/tmp/iosqa2/drv`, and the QA servers are
  stopped.
