# Phone app release QA, iPhone round 3: PR #1375 re-check, first-impression sweep, Android smoke (2026-12-06)

Review only. No product code changed, nothing committed.

- **Build:** worktree `wisp-ios-fix`, branch `fix/ios-release-r1` = PR #1375 at `d388a936`. `npm ci`, `cd mobile && npm ci &&
  npm run sync:ios`, `xcodebuild … -configuration Debug -sdk iphonesimulator -derivedDataPath /tmp/wisp-iosqa-r3-dd
  CODE_SIGN_IDENTITY=- build` (BUILD SUCCEEDED; `otool -L` shows no SafariServices at load). Android: `cd mobile && npm run
  build` with `ANDROID_HOME` set (the first try failed only on "SDK location not found") → `app-debug.apk` 18:18.
- **Devices:** iPhone 17e (`4E8A738B…`, rebooted, app uninstalled, fresh install), iPhone 18 Pro Max (`FC1ED2EC…`, booted
  fresh, uninstalled, fresh install), iPhone 17 (`D53A1AF0…`, signed in, PR build installed over), all iOS 27.2. iPhone 18
  Pro untouched. Android `emulator-5554`.
- **Driving:** round 2's XCUITest driver (`/tmp/iosqa2/drv`) for real touch (taps, drags, long-press, real keyboard typing,
  rotation, SpringBoard alerts); round 1's in-page script only for timing (`performance.now()`, rAF). Screen video with
  `simctl io recordVideo` for launch and Send. Sign-in codes approved on grid.trywisp.dev in the Mac's Chrome (m0xoo).
- **Screenshots/video:** `docs/qa/mobile-release/ios-r3/` (not for git). Working files: `/tmp/iosqa3/`.

## Verdict

**Ready with known issues. Score 82/100** (r1 42, r2 66).

Every round-2 major is fixed with real touch: edge-swipe Back works on every page tried, cold start is back to main's
speed (r2's slow number was largely the XCUITest driver, see Numbers), the offline send now says *Waiting to send* and
goes out on reconnect, the grabber drags, long-press doesn't select, and the closing tap is swallowed on both phones.
A brand-new user on the 17e goes install → launch → Apple-first sign-in → device code → *Your cloud wisp* list → New
task → answer in 37 s → follow-up → Stop without a hitch.

What keeps it from "ready":

1. **IOS-22 (major, Pro Max only):** rotating the 18 Pro Max to landscape on Tasks focuses the split view's empty
   composer, so the keyboard jumps up over the screen on every rotation, and the composer itself is hidden behind it.
2. **IOS-23 (minor):** IOS-21's keyboard band is not fixed: 78 pt of white (dark: black) between New task's grey sheet
   and the keyboard, on all three iPhones.
3. Shared-code minors found on Android: a 3+ s spinner on Send when offline (IOS-25), Undo that doesn't undo while
   offline (IOS-26), and list letter shortcuts firing from a hardware keyboard (IOS-27).

## Round-2 fixes: verification (real touch)

| # | PR says | r3 | Evidence |
|---|---|---|---|
| IOS-08 black launch | needed a sim reboot | **verified** | Rebooted 17e and fresh 18 Pro Max: `splashboardd` "launch image generation completed", no "Estimated size" rejection. Launch shows wisp's mark on white (`00-17e-first-launch.mp4`) |
| IOS-12 small layout | 2 of 3 | **verified** | Changes sheet's tab strip (Changes/PR/Shell/Preview/Thread) sits inset in its rounded track (`22-17e-changes.png`); count pills centred |
| IOS-13 no edge swipe | fixed | **verified** | Real edge drags (x 3→320) went Back on the task page, Notifications → Settings → Tasks, and in landscape (task → list), 5/5. A held half-swipe stays put. The page doesn't follow the finger (see IOS-32) |
| IOS-14 cold start | fixed (lazy SafariServices) | **verified** | Without the driver: 17e 1.16–1.22 s steady, 18 Pro Max 1.12–1.83 s (r1 main baseline 1.17–1.27 s). With the driver attached: 3.98–4.71 s and 4.06–4.60 s. The fixer's suspicion is right |
| IOS-15 notifications copy | notes only while open | **verified** | Settings → Notifications: *"On · only while wisp is open; the iPhone app has no push yet"* (`18-17e-notifications.png`) |
| IOS-16 ticking timer for a task never sent | Waiting to send + offline bar | **verified on Android** (shared code) | Emulator network off: the list shows *"Your cloud wisp is offline · last updated 06:20 PM · Retry"*; Send → task page *"Waiting to send: Your cloud wisp isn't connected. It starts once it's back"*, no timer (`a11`, `a13`). Network back: it started in < 20 s and answered. Not reproducible on iPhone (no way to cut a simulator's network; the iPhone's + offers no SSH) |
| IOS-17 grabber drag | fixed | **verified** | 17e: 3/3 drags from the grabber close *Add another account*; a slow drag follows the finger (`14-17e-sheet-middrag.png`). Android: 4/4 on Add computer |
| IOS-18 long-press selects | fixed | **verified** | 0.8 s real press: row lifts, menu opens, no selection handles (`15-17e-longpress.png`). Tap outside closes it without opening anything |
| IOS-19 closing tap opens the row | fixed both phones | **verified** | 17e: You menu + tap on a row, 5/5 closed with the list kept. Android: row ⋮ menu + tap on *Mac over SSH*, 3/3 closed, no password sheet (`a04-*`) |
| IOS-20 agent picker stays open | owner's design A | **not changed (by design)** | Not re-tested |
| IOS-21 white strips | fixed | **partly** | Task page status-bar strip is the bar's `#f9f9f9` now; light landscape header spans the width. **Keyboard band still there** (IOS-23); dark landscape task page has black gutters (IOS-24) |

### Round-1 fixes: no regressions

| # | r3 |
|---|---|
| IOS-01 blank screen | every launch rendered (≈60 launches across 3 devices) |
| IOS-02 field zoom | no zoom on New task, follow-up or the sign-in sheet (full-width layout with the real keyboard) |
| IOS-03 keyboard pans | header stays, follow-up composer sits on the accessory bar (`09-17e-followup-typed.png`) |
| IOS-04 SSH on iPhone | + → *Add another account* only (Apple / GitHub / Google / own Grid) (`13-17e-add.png`) |
| IOS-05 Apple first | *Continue with Apple* first on onboarding (17e light, 18 Pro Max dark) and in Add another account. Apple sign-in itself not run (m0xoo is a GitHub account) |
| IOS-06 notifications | iOS permission prompt comes in context, ~1 s after the first Send; Allow tapped; switch reads On |
| IOS-07 sign-in in app | GitHub opens in the in-app Safari sheet; closing it leaves the code sheet (*RHQR-GBTN*, Open GitHub again, Copy code); Allow in Chrome → signed in ~1–2 s later with a *Signed in as m0xoo* toast |
| IOS-09 New task speed | 135–173 ms touch → focused composer |
| IOS-10 headers | Crew's icons in the bar row above the large title; grouped grey status strips |
| IOS-11 Stop alert | *Stop Claude Code? · The run ends where it is.* Cancel / Stop → *Partly done · Stopped* |

## New findings

### IOS-22 · major · ios (Pro Max landscape) · Rotating to landscape raises the keyboard over the list

- **Steps:** 18 Pro Max, Tasks list, rotate to landscape (real `XCUIDevice` rotation). Repeat after rotating back.
- **Actual:** landscape shows a split view (list | *What should wisp do next?*). Its empty composer takes focus, so the
  keyboard comes up over most of the screen at once, 2/2 rotations (`34-18pm-dark-land-list.png`,
  `37-18pm-land-again.png`). The composer stays behind the keyboard and its accessory bar, so you'd be typing blind.
  After Done the split looks right (`35-18pm-dark-land-split.png`). The 17e stays one column in landscape, so it's fine.
- **Expected:** no autofocus on a phone, whatever the width. Focus only on a tap in the field. If focused, the field
  sits above the keyboard.
- **Area:** the home composer in the wide layout (`plugins/shell-home/ui`, greeting `shell-home.greeting`), and whatever
  focuses it on mount (`PromptCard` `autofocus`, `packages/ui/src/composer/PromptCard.tsx:58`). Gate on touch or iPhone.
  Also check IOS-03's resize in landscape.

### IOS-23 · minor · ios · New task's keyboard band is still white/black (IOS-21 leftover)

- **Steps:** New task with the keyboard up.
- **Actual:** pixels at x=5 pt: sheet `#f2f2f7` down to y 448 (17e) / 478 (17), then **`#ffffff` for 78 pt** around the
  accessory bar, then the keyboard. Dark (18 Pro Max): sheet `#1c1c1e`, band `#000000`. All three iPhones, fresh installs
  and the 17 (`06-17e-newtask.png`, `33-18pm-dark-newtask.png`, `42-17-newtask-kbd.png`).
- **Expected:** the band is the sheet's grouped grey, as the PR says.
- **Area:** `mobile/ios/App/App/ViewController.swift` (window paint from `underPageBackgroundColor`); it may read the colour
  before the sheet sets it, or the web view's own bottom shows.

### IOS-24 · polish · ios · Dark landscape task page: black gutters beside a #111 column

- **Steps:** dark, task page, landscape (17e).
- **Actual:** content column `#111111` from x 47 to 797 pt, pure black `#000` in the 47 pt safe-area gutters on each side
  (`26-17e-dark-land-task.png`). Light is uniform white.
- **Area:** the landscape side-inset colour from the IOS-21 fix covers the bars but not the task page's canvas.

### IOS-25 · minor · shared (seen on Android) · Offline Send spins on the composer for 3+ s

- **Steps:** cloud computer unreachable (emulator network off), New task → type → Send.
- **Actual:** 3 s after the tap it is still on New task with Send's spinner (`a12-offline-sent.png`); by 13 s it's on the
  task page with *Waiting to send*. Online, Send → task page is 0.1–0.2 s on the iPhone.
- **Expected:** when the computer is known offline, go straight to the task page with *Waiting to send* (ADR-0017: one
  frame).
- **Area:** the New-task send path waiting on the server's ack before navigating (shell-home / runtime client outbox).

### IOS-26 · minor · shared (seen on Android) · Undo on "Marked done" does nothing while offline

- **Steps:** offline, mark a task done → tap *Undo* on the toast.
- **Actual:** the outbox (IndexedDB `wisp-client` → `kv.pending`) still held `runtime.setState {state: done}` after Undo.
  On reconnect the task went done.
- **Expected:** Undo cancels the queued write (or queues its inverse).
- **Area:** the toast's undo vs the sync outbox (`packages/sync` / client pending queue).

### IOS-27 · minor · shared · List letter shortcuts fire from a hardware keyboard on the phone

- **Steps:** Android, Tasks list, nothing focused, type letters with a hardware keyboard (`adb input text`; also iPad or
  Bluetooth keyboards).
- **Actual:** `o` opened a task, `a` archived it, `e` marked it done (*Marked done* toast), with no confirmation.
- **Expected:** on phones, no single-letter destructive shortcuts, or only with a modifier.
- **Area:** `packages/shell/src/builtins-later.ts:275-305` (`shell.done` `e`, `shell.archive` `a`, `shell.open` `o`, `shell.new` `n`).
- **Note:** this hit *Rfiveqa · Check-in* (`01a24a41…`) by accident. I restored it through wisp Cloud
  (`archived: false`, `state: review`, as before).

### IOS-28 · minor · ios · First launch: about 1 s of blank white between the launch image and the first screen

- **Steps:** fresh install on the rebooted 17e, launch, record.
- **Actual:** tap 1.55 s → icon zooms in → wisp mark on white till ~3.2 s → **plain white 3.26 → 4.2 s** → Computers
  sign-in screen at ~4.23 s (2.7 s total) (`00-17e-first-launch.mp4`). Warm launches don't show the gap.
- **Expected:** the mark stays until the first screen paints.
- **Area:** launch-screen hand-off (`ViewController` / Capacitor splash hide before first render).

### IOS-29 · polish · ios · Both computers say "Offline" right after sign-in

- **Steps:** sign in on the fresh 17e.
- **Actual:** the first Computers frame lists *Your cloud wisp · Offline · Cloud* and *Mokhless-MacBook-Pro · Offline*,
  then the app opens the cloud list (`05-17e-after-allow.png` sequence). Both were Online a moment later.
- **Expected:** *Connecting…* until the first check answers.

### IOS-30 · polish · ios · Send's VoiceOver label mentions keys the iPhone doesn't have

- **Actual:** `Launch (Enter · Shift+Enter for newline)` and `Send (Enter · Shift+Enter for newline)`.
- **Expected:** `Send` (the keyboard hint is for desktop).

### IOS-31 · minor · ios / cloud · Changes took 10–30 s the first time

- **Steps:** long-press *Repo check-in baseline* → Changes.
- **Actual:** *Reading the changes…* for 10–30 s, then *No changes yet*. Opened again: 1.5 s. Probably the box
  waking the worktree after its new image, but the sheet gives no sign of progress.

### IOS-32 · polish · ios · Edge swipe doesn't track the finger

- With Animations off (the default), the page doesn't move while the finger is down. It jumps to the previous page on
  release. iOS users expect the page to follow. Not tried with Animations on.

### Polish, no ID

- The last-opened row stays highlighted on the phone list after Back (`25`, `27`).
- The collapsed list header keeps an icon-only project chip with an empty band under it (`29-17e-dark-list-scrolled.png`).

## Question for the lead (not a defect)

A cold start on a signed-in phone opens **Computers** even if you left it on Tasks (2/2 on the 17, and on the 17e). The
code says this is on purpose: `mobile/web/src/boot.ts` `openOnComputers` ("whatever the last place was") and
`launch.ts` ("the app still opens on Computers, ADR-0065 open question 3"). The lead notes say *R1-03: keep MOB-04 (cold
start lands on list)*. If "list" means the task list, this is a gap.

## Numbers

| | r1 | r2 | r3 |
|---|---|---|---|
| Cold start, launch → navigation, **no driver** | 1.17–1.27 s (main) | — | **17e 1.16–1.22 s**, 18 Pro Max 1.12–1.83 s, 17 1.23–2.05 s (first after install/boot 2.9–5.7 s) |
| Cold start, **driver attached** | — | 2.36–2.65 s | 17e 3.98–4.71 s, 18 Pro Max 4.06–4.60 s |
| Navigation → first render | ~0.13 s | 0.12–0.18 s | 0.12–0.21 s |
| First launch after install, tap → first screen (video) | — | — | 2.7 s (incl. ~1 s white, IOS-28) |
| Resume, `visible` → second frame | — | 45 / 92 / 118 ms | 115 / 102 / 104 ms |
| New task: touch → composer focused | 670 ms | 179 ms | 173 / 135 / 136 ms |
| Send → task page (video, cloud online) | — | 120 ms (bubble) | ≤ 0.1–0.2 s (skeleton → bubble + *working*) |
| Back: touch → list | — | 116 ms | 162 / 132 / 133 ms |
| List fling (2 real flings, 4 s of frames) ×3 | — | p50 17.0, p95 20.0, max 43 ms | p50 17.0, p95 18–19 ms, max 98 / 35 / 33 ms, 1 frame over 50 ms in 3 runs |
| Sign-in: Allow in browser → list | — | — | ~1–2 s |
| Cloud task "reply hi" | — | Mac 32 s | cloud 37 s, $0.22 |
| Android cold start (`am start -W` TotalTime) | — | — | 1.13–1.28 s (2.1 s first after install) |

## Android smoke (emulator-5554, this branch's APK)

| Check | Result |
|---|---|
| Cold start | 1.13–1.28 s, opens on Computers |
| Add computer has SSH | ✓ *Scan the code* + *Connect over SSH instead* (Address, Name, Add) (`a02-add.png`) |
| Stay connected switch | ✓ present, on |
| IOS-19 tap outside a menu | ✓ 3/3, no row opened |
| IOS-16 offline | ✓ list offline bar + *Waiting to send*; sent on reconnect (IOS-25 on the delay) |
| Grabber drag | ✓ 4/4 |
| Notifications | ✓ app in background → *"wisp: IOSQA r3 Android offline send"* with the answer text |
| Signed back in to wisp Cloud as m0xoo | ✓ device code *GZPP-BSBH* approved from the Mac's Chrome; first sign-in opened *Your cloud wisp* |

## Not tested, and why

- **Apple sign-in itself:** the QA account is GitHub. Only the button order was checked.
- **An unreachable computer on the iPhone:** no SSH there, and the simulator's network can't be cut. Checked on Android.
- **Notification banner and tap on iPhone:** the permission prompt and switch only.
- **Edge swipe with Animations on, IOS-20:** owner's design, unchanged.
- **Real iPhone hardware, APNs.**

## Left behind

- **iPhone 17e:** booted, light, signed in as m0xoo (new device session), notifications allowed, PR build with the
  timing script injected into its bundle. It polls 127.0.0.1:8765 (the QA server, still running from r1/r2).
- **iPhone 18 Pro Max:** shut down. Signed in as m0xoo (new device session), dark, PR build with the timing script.
- **iPhone 17:** booted, light, still signed in. PR build installed over r2's, timing script injected. The XCUITest runner
  `qa.wisp.driver.xctrunner` is still installed on all three (`xcrun simctl uninstall <udid> qa.wisp.driver.xctrunner`).
  All driver processes are stopped. I killed a leftover driver on the 17 from 14:56.
- **Android emulator:**
  - This branch's APK is installed.
  - It's signed in to wisp Cloud as m0xoo again. *Test Cloud* (127.0.0.1:4611) and *Mac over SSH* are untouched.
  - Wi-Fi and data are back on.
  - The DevTools forward is removed.
- **wisp Cloud (m0xoo):**
  - New device sessions: 17e, 18 Pro Max, Android (*Phone (wisp app)*).
  - Tasks *IOSQA r3: reply with just the word hi* (`01a24c4d…`) and *IOSQA r3 Android offline send* (`01a24c61…`) are
    **archived**.
  - *Rfiveqa · Check-in* was restored after IOS-27 (rev 19, `review`, not archived).
- **Worktree:** only untracked `docs/qa/mobile-release/`, this report, and the build's `…/xcshareddata/swiftpm/`. Build
  outputs: `/tmp/wisp-iosqa-r3-dd`, APK in `mobile/android/app/build`. Working files: `/tmp/iosqa3/`.
- **Processes:** the r1/r2 QA servers on 8765 and 8766 are still running (8766 restarted by me), both started detached.
