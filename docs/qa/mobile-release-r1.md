# Phone app release QA, round 1 (2026-12-05)

Reviewer only: no product code changed. Build: debug APK from `main` at `17ec091a` (`mobile` 1.0.0-alpha.28),
installed with `adb install -r` on emulator-5554 (avd wisptest, Android 16, 1080×2424), then `pm clear` for a true
first open. Real grid: https://grid.trywisp.dev, account `m0xoo`. iOS look: `mobile/web` vite preview
(`?platform=ios`, mock computers) in Playwright WebKit at 390×844 and 375×667, light and dark, plus grid.trywisp.dev
in WebKit at the same sizes. Screenshots: `docs/qa/mobile-release/r1-*.png`.

## Summary

Sign-in to wisp Cloud works end to end, and a task runs on the cloud computer, streams, finishes and takes a
follow-up. But the first impression has three blockers and several majors:

1. **After Send on New task nothing happens for ~5–8 s**, then the app jumps into the task by itself (R1-01).
2. **Connect over SSH can't work for a new user:** the app never asks for the password and never says why the
   computer is Offline (R1-02).
3. **Right after sign-in, and after every cold start, the cloud computer reads "Current · Online" but Tasks
   refuses with "Open a computer first"** (R1-03).

Also: an offline crew member is created with no computer (R1-04), Crew shows another computer's crew (R1-05),
a signed-in cold start burns ~42 s of CPU (R1-06), and the iOS Add computer sheet is laid out wrong (R1-07).

The GitHub/Google login inside the phone's browser needed a human (no GitHub or Google session on the emulator).
I approved the phone's device code from the Mac's signed-in browser instead (`/activate?code=…&app=android` →
**Allow**). Everything after that ran for real.

## Findings

| id | sev | platform | finding |
|---|---|---|---|
| R1-01 | blocker | both | Send on New task gives no feedback, then yanks you into the task |
| R1-02 | blocker | android | SSH: no password prompt, Offline with no reason |
| R1-03 | blocker | both | "Current · Online" cloud computer, but Tasks says "Open a computer first" |
| R1-04 | major | both | Crew/Stuff work with no computer; a crew member gets created into nowhere |
| R1-05 | major | both | Crew shows the other computer's crew (Mac) while the cloud is Current |
| R1-06 | major | android | Signed-in cold start: TotalTime 8.6–11 s, ~42 s CPU |
| R1-07 | major | ios | Add computer sheet: wrong order, no spacing, no Scan option |
| R1-08 | major | android | Address field auto-capitalises and autocorrects |
| R1-09 | major | both | Tapping an unreachable SSH computer makes it Current (drops the working cloud) |
| R1-10 | minor | both | Toast for another task covers New task's header (close, agent picker) |
| R1-11 | minor | both | List says "Starting up" while the task page says "working 28s" |
| R1-12 | minor | both | Device code shown small, inline, in the button row |
| R1-13 | minor | android | Hot resume is 1.7 s; a black frame on resume |
| R1-14 | minor | android | Sign-in leaves GitHub's login tab open in Chrome (not a Custom Tab) |
| R1-15 | minor | android | New task: prompt focused but no keyboard |
| R1-16 | minor | android | Composer floats mid-screen for ~0.5 s after send (keyboard closing) |
| R1-17 | minor | android | Dark theme and landscape: system bars stay light grey |
| R1-18 | minor | both | First screen copy assumes wisp on a computer; Cloud is the secondary button |
| R1-19 | polish | android | Blue square tap highlight on Send |
| R1-20 | polish | android | Bottom sheets leave a scrim strip above the gesture bar; sheet jumps on error |
| R1-21 | polish | android | Crew dialog uses native "Please fill out this field." bubble; name placeholder looks like a value |
| R1-22 | polish | android | Computer ⋮ menu has an empty gap above "Remove from this phone" |
| R1-23 | polish | both | Copy: "Its first SSH key is kept."; error + helper stacked under Address |
| R1-24 | polish | ios | Grouped list: no gap between sections; inverted grouped colours; ↵ send icon |
| R1-25 | polish | both | Truncated names: "Mokhless-MacBoo…", "Cloud compu…" |
| R1-26 | polish | both | `favicon.ico` 404 in the app's WebView console |

### R1-01 · blocker · both · Send on New task: silence, then a surprise jump

- **Steps:** signed in, open *Your cloud wisp* → **New task** (project *wisp*, Claude Code) → type a prompt → Send.
- **Expected (MOB-07):** back to the list at once with a *Sent to Claude* toast and the new row, or the task
  opening at once.
- **Actual:** the prompt clears and New task stays open, empty, with no toast, no row and no pending state
  (`r1-01-after-send-nothing.png`). Close it and the list has no new task. ~5–8 s later the app navigates by
  itself into the task (*Claude Code is working*, `r1-01b-task-opens-itself.png`), even though you're now on the
  list. A user will send it again.
- **Why:** the first send on a cloud box queued `git.checkout {url: github.com/WispAgents/wisp.git}` to the box
  (seen in the outbox, IndexedDB `wisp-client` kv `pending…`) before the session existed. Nothing is shown while
  the clone runs, and the late "open the new task" fires whatever screen you're on.
- **Area:** New task send / launch flow in `packages/shell` (home → `runtime.create` with `git.checkout` first);
  the command needs `pending` UI per ADR-0017.

### R1-02 · blocker · android · Connect over SSH: no password, no reason

- **Steps:** Computers → **+** → *Connect over SSH instead* → `wispqa@10.0.2.2` (the host Mac's sshd) → **Add**,
  then tap the row. Same with `me@10.255.255.1` (unreachable).
- **Expected:** README: *The password signs in once, adds the phone's key*. A password prompt when the key is
  refused; a clear reason when the host can't be reached (timeout, refused, wrong password).
- **Actual:** the computer is added at once (*Added 10.0.2.2*), shows *Connecting* then *Offline*, and nothing else.
  There's no password field anywhere and no error text (`r1-02-ssh-offline-no-reason.png`). Calling the bridge
  directly returns the reason the UI drops: `Authentication failed: the machine refused this phone's key.`
  The unreachable host takes ~45 s to reach *Offline*, also with no reason.
- **Area:** `mobile/web/src/bridge.ts:79` has `connect(id, {password})` but nothing in `mobile/web/src` passes a
  password (`git grep -i password -- mobile/web/src` finds only the type). `add.ts:65` surfaces only a refused host
  key; every other `unreachable` reason is dropped. `ui/Computers.tsx` row status.

### R1-03 · blocker · both · "Current · Online" but Tasks refuses

- **Steps:** finish sign-in (or cold-start the app when signed in) → the list shows *Your cloud wisp · Current ·
  Cloud computer · Online* → tap **Tasks**.
- **Expected:** the current, online computer's tasks.
- **Actual:** toast *Open a computer first: its tasks show here once it connects.* You have to tap the row.
  It happens right after sign-in and again on every cold start (`r1-03-current-online-tasks-refused.png`).
  After sign-in the app doesn't open the cloud computer either; it stays on the list.
- **Area:** `packages/shell/src/frame/PhoneNav.tsx:18` (`shell.tasksReady`), set from `mobile/web/src/launch.ts`.
  Either open the Current computer on start, or don't label it Current.

### R1-04 · major · both · Crew and Stuff work with no computer

- **Steps:** fresh install (no computer) → **Crew** → **Add member** → type *Ada* → **Add to crew**.
- **Expected:** like Tasks: say a computer is needed, or disable Add.
- **Actual:** *Ada · On call* appears and survives an app restart (`r1-04-phantom-crew-no-computer.png`).
  `crew.create` sits in the outbox forever (`pending` with `peer: "phone"`). After sign-in, Ada shows mixed into
  the other computer's crew (R1-05) and is never created anywhere. Stuff's **Add files** is also offered with no
  computer. Tasks is the only destination that's gated.
- **Area:** `PhoneNav.tsx` `off()` gates only `tasks`; `@wisp/client` outbox keeps mutations for a peer that
  doesn't exist.

### R1-05 · major · both · Crew shows another computer's crew

- **Steps:** sign in (account has *Your cloud wisp* + *Mokhless-MacBook-Pro*); before opening a row, tap **Crew**.
- **Expected:** the Current (cloud) computer's crew (it has none), or a clear "which computer" label.
- **Actual:** 8 members: the Mac's crew plus the phantom Ada (`r1-05-crew-shows-other-computer.png`). After
  tapping the cloud row, Crew shows *No crew yet*. The app also syncs the Mac in the background (cached rows:
  Mac 740 sessions, 413 crew jobs, 23 stuff items; cloud 4 sessions) though the user never opened it.
- **Area:** `mobile/web/src/peers.ts` / `launch.ts`: which peer the entity store follows before a computer is opened.

### R1-06 · major · android · Signed-in cold start is slow and CPU-heavy

- **Measured:** `am start -W` TotalTime **2346 ms** on a fresh install (empty), **9263 / 8627 / 10950 ms** signed in
  (3 runs). WebView FCP 3.9 s after navigation start, DOMContentLoaded 2.5–3.3 s. The app process used **~42 s of CPU**
  (`/proc/<pid>/stat` utime+stime 4361 ticks) in its first ~60 s on the Computers screen, then went idle (1 tick / 10 s).
  `top`: the app at 137 % CPU during start. The splash logo shows for several seconds (`r1-06-cold-start-settled.png`
  is the settled screen).
- **Caveat:** the emulator was short on memory (2.5 GB, 1 GB swapped) and the host load average was ~12, so the
  absolute numbers are inflated. The 4× gap between empty and signed-in, and the 42 s of CPU, are the app's.
- **Likely cause:** hydrating every cached computer's rows from IndexedDB on start (740 sessions + 413 crew jobs for a
  computer the user didn't open) and syncing all of them at once.
- **Area:** `@wisp/client` cache hydration, `mobile/web/src/peers.ts`.

### R1-07 · major · ios · Add computer sheet layout is broken

- **Steps:** preview `?platform=ios`, Computers → **+**.
- **Actual (`r1-07-ios-add-computer-sheet.png`):** section header *CONNECT OVER SSH*, then fields with no spacing
  between the helper and the next label (*you@host, or you@host:2222* runs into *Name*), a small left-aligned **Add**,
  and the section's explanation (*Type how you reach it…*) **below** the Add button. There's no *Scan the code*
  (Android has it). Expected HIG: grouped fields in an inset section, footer text under the group, the action in the
  nav bar (**Add**) or a full-width button.
- **Area:** `mobile/web/src/ui/` Add computer sheet, iOS variant of the kit form/section.

### R1-08 · major · android · The address field auto-capitalises

- **Steps:** Add computer → tap Address → type `studio`.
- **Actual:** Gboard capitalises it to *Studio* and suggests words (`r1-08-address-autocapitalised.png`). Typing
  `you@host` gives `You@host`, a different user name, so SSH fails silently (R1-02).
- **Fix hint:** the input has `inputmode=url` but no `autocapitalize="off"` / `autocorrect="off"` (checked over CDP:
  `autocapitalize: ""`).

### R1-09 · major · both · Tapping an unreachable computer makes it Current

- **Steps:** with *Your cloud wisp* Current and Online, tap the Offline SSH row.
- **Actual:** the SSH row becomes *Current* at once and the cloud loses it, while the SSH connect spins for ~25 s and
  ends Offline with no message (`r1-23-tap-unreachable-becomes-current.png`). The user is left on a computer that
  doesn't work. Switch Current only once the connect succeeds.

### R1-10 · minor · both · A toast covers New task's header

A *"…is ready · Open"* toast for a task on another computer appears at the top of New task, over the close button
and the agent picker, for several seconds (`r1-09-toast-covers-header.png`).

### R1-11 · minor · both · List and task disagree on status

While a follow-up runs, the list row says *Starting up* and the task page says *Claude Code is working · 28s ·
0 actions* (`r1-10-list-starting-up-vs-working.png`).

### R1-12 · minor · both · The device code is easy to miss

The sign-in sheet shows `DWCB-FQMB` in small mono text inline with *Waiting for you to allow it…*
(`r1-11-device-code-small.png`). The user has to match it on the grid page, so it should be large and on its own line.

### R1-13 · minor · android · Hot resume is 1.7 s, with a black frame

Home → reopen: `am start -W` LaunchState HOT, TotalTime **1713 ms**. Once (returning from Chrome after sign-in) the
app showed a full black screen for over 1.5 s before drawing.

### R1-14 · minor · android · Sign-in opens full Chrome, and the tab stays

**Continue with GitHub** opens the GitHub login in a normal Chrome tab, not a Custom Tab. After sign-in the tab stays
in Chrome; pressing Back from the app's root later landed on that GitHub login page.

### R1-15 · minor · android · New task focuses the prompt without a keyboard

The caret is in *What should I go do?* but the keyboard doesn't come up; you have to tap the field.

### R1-16 · minor · android · The composer floats after sending

Right after Send with the keyboard up, the composer sits mid-screen over a blank lower half for ~0.5 s
(`r1-13-composer-floats-after-send.png`). Same blank half after closing the keyboard in the Add computer sheet.

### R1-17 · minor · android · System bars don't follow dark theme or landscape

In dark theme the status bar and gesture-bar area stay light grey (`r1-14-dark-status-bar.png`). In landscape
there's a grey band on the left (cutout side) and at the top and bottom (`r1-15-landscape-grey-bands.png`).
Expected edge-to-edge with themed system bars.

### R1-18 · minor · both · The first screen leads with the harder path

The first screen (`r1-00-first-screen.png`) says *On your computer, open wisp and choose Machines → Add to your phone,
then Add computer here.* It offers **Add computer** first and **Sign in to wisp Cloud** second, both tonal, at
different widths. README says the first screen is *Continue with GitHub / Google*. A new phone user without wisp on a
computer has to find Cloud in the second button. *Machines* is a desktop term. The splash logo also fades over the
first screen (a grey circle over the content).

### R1-19 · polish · android · Blue tap highlight

Tapping Send shows a light-blue square behind the round button (`r1-12-tap-highlight-square.png`).
`-webkit-tap-highlight-color` isn't cleared in the app.

### R1-20 · polish · android · Bottom-sheet scrim strip and jump

Every bottom sheet (sign-in, device code, Add computer) ends above the gesture bar with a grey scrim strip under it.
The status bar isn't scrimmed (`r1-16-sheet-bottom-strip.png`). The Add computer sheet grows 20 px when the
*Type its address.* error appears.

### R1-21 · polish · android · Crew dialog

Add member is a centred desktop-style modal, not a sheet. The step tabs are cut off (*Where & ho…*), and the keyboard
comes up over half of it. Its name field shows *Ada* as a placeholder, which reads as a value. **Add to crew**
then shows the browser's native *Please fill out this field.* bubble (`r1-17-crew-dialog-native-validation.png`).

### R1-22 · polish · android · Gap in the computer menu

The row ⋮ menu has an empty ~40 px gap between *Rename* and *Remove from this phone* (`r1-18-menu-gap.png`).

### R1-23 · polish · both · Add computer copy

*Type how you reach it. Its first SSH key is kept.* is jargon for a first-time user. Under Address, the error
(*Type its address.*) and the helper (*you@host, or you@host:2222*) show together; M3 replaces the helper with the
error. The Remove dialog says *Its tasks stay on it and wisp keeps running there* even for a computer that never
connected.

### R1-24 · polish · ios · Grouped lists and the send icon

Computers (`r1-19-ios-computers.png`): *IN THE BACKGROUND* sits right against the group above (HIG inset-grouped
sections have ~35 pt between them). The colours are inverted: a white page with grey cells; iOS uses grey grouped
background and white cells. The *OTHER COMPUTERS* header shows with no first group. New task (`r1-20-ios-new-task-se.png`)
sends with a grey ↵ glyph; iOS uses a filled arrow-up circle. The side-panel segmented control scrolls sideways
(*Token…* cut off).

### R1-25 · polish · both · Truncated names

*Mokhless-MacBoo…* and *Current · Cloud compu…* truncate on a 412 dp phone because the status pill and ⋮ take the
row's width. The task title in the header truncates too (*Reply with the word hello and …*).

### R1-26 · polish · both · favicon 404

The only console error in the app's WebView: `Failed to load resource: 404 https://localhost/favicon.ico`.

## Passed

- **Build:** `npm install` + `cd mobile && npm run build` builds the web bundle and `cap sync`. Gradle then needs
  `ANDROID_HOME` (or `local.properties`); README only mentions `JAVA_HOME`. With
  `ANDROID_HOME=~/Library/Android/sdk ./gradlew assembleDebug`: `app-debug.apk` 12.97 MB, installs over the old build.
- **Fresh install cold start:** TotalTime 2346 ms, first screen drawn by ~1 s after the activity shows.
- **Sign in to wisp Cloud:** sheet → Continue with GitHub → device code `XXXX-XXXX` → grid page *Let this device in?*
  with the same code → **Allow** → the app shows the account section (*Mokhles elheni · @m0xoo · GitHub*) within
  ~2–4 s, *Your cloud wisp* Connecting → Online in ~5–10 s. The *Your computer* entry (the Mac) shows Online.
- **Task on the cloud computer:** Claude Code answered `hello` in 37 s ($0.22); the follow-up `bye` in 36 s;
  *working Ns* counter and Stop shown while running; the result renders with its actions row; no sideways scroll.
- **Navigation:** Android Back from a task returns to the list; Back closes sheets and menus first; tab switches
  draw the new destination in the first frame captured (~50 ms + screencap); landscape switches the bottom bar to a
  rail with New task on top.
- **Add computer validation:** empty → *Type its address.*; `studio` → *Add your user name: you@host.*
- **Remove from this phone:** confirm dialog, *Removed … from this phone* toast, Current falls back to the cloud computer.
- **Dark theme** content colours (list, task, composer, sheets) on Android and iOS look right.
- **Console/logcat:** no page errors or exceptions in a full session (only the favicon 404); no app errors in logcat.
- **iOS look (preview):** loads in ~0.5 s in WebKit; no sideways overflow at 390 and 375 wide; large titles, compose
  button top-right, Cancel on New task, iOS tab bar; sign-in sheet fine in dark.
- **grid.trywisp.dev in WebKit at 390/375**, light and dark: no overflow, sign-in buttons full width. (Polish: the SSO
  field touches its button; *(app reviewers)* on the public page.)

## Not tested, and why

- **GitHub/Google login inside the phone's own browser:** no session on the emulator, and it needs a password. I
  approved the device code from the Mac's signed-in browser (same `/activate` page and Allow).
- **A successful SSH connect with a password:** no test machine with a known password, and the app has no password
  prompt anyway (R1-02). The scan-QR path needs a camera and a desktop wisp showing the code.
- **Answering an agent question:** no task asked one.
- **A native iOS app:** none exists. The iOS look was checked in the mock preview only, so real-data screens
  (cloud tasks) weren't seen in the iOS look.
- **Notifications in the background** (MOB-09/16) and **Stay connected** over time: out of scope for this round.

## State left behind

- The emulator has the new debug build, signed in to wisp Cloud as `m0xoo` (device *Phone (wisp app)*), on
  its Tasks list, light theme, portrait (auto-rotate left off).
- The old install's *Studio Mac* SSH entry, which was Offline, was wiped by `pm clear`.
- One task was created on the cloud box: *Reply with the word hello and nothing else.* (plus the follow-up).
- The phantom crew member *Ada* is still in the app's outbox; it was never created on a computer.
- The two test SSH computers were removed.
