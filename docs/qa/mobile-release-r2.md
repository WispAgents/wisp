# Phone app release QA, round 2 (2026-12-06)

This round only reviewed. No product code changed. Build: the debug APK of `fix/mobile-release-r1` that was already
on emulator-5554 (installed 02:22, which matches `22f4130f`; HEAD `95a668af` only merges main in). The emulator is
avd wisptest, Android 16, 1080×2424 at 420 dpi, signed in to wisp Cloud as `m0xoo`. iOS look: `mobile/web` vite
preview on :5197 (`?platform=ios`, mock computers) in Playwright WebKit at 390×844 and 375×667, light and dark.
Host load stayed high the whole time (`uptime` load 3.9–4.6 during the start measurements and 7–13 during the
scroll/CPU work), so each timing below carries its load. Screenshots: `docs/qa/mobile-release/r2-*.png`.

## Summary

Round 1's first-open blockers are fixed. Send opens the task in under 0.5 s. SSH asks for a password and says why a
computer is Offline. Tasks works after sign-in and after a cold start. Cold start went from 8.6–11 s to 1.0–1.4 s.
A task on the cloud computer ran, streamed, took a follow-up, was stopped, asked a question, got its answer from the
phone and showed its diff.

Not release-ready yet. The majors, in order:

1. **Back does two things when something is open** (R2-01). With a menu, sheet or dialog open, Android Back closes
   it and also navigates. From the Tasks ⋮ menu it exits the app. Round 1 had passed this.
2. **No notifications from a cloud computer in the background** (R2-02). Nothing keeps the app alive for a grid
   computer and there is no push, so Android freezes the app. A task that finished while the app was in the
   background posted nothing in 95 s, even with the permission granted. The permission is never asked for unless
   the user finds Settings → Notifications.
3. **An agent's question timed out while the app was in the background** (R2-03). The task ended *Blocked:
   "My question timed out before you answered"* about a minute after it started.
4. **Tasks shows a computer that isn't Current** (R2-04). After tapping an unreachable SSH computer, Computers still
   marks the cloud computer *Current*, but Tasks (and Crew) switch to the dead SSH computer.
5. **Show tasks from → another computer shows a false "No tasks on Mokhless-MacBook-Pro yet"** (R2-05). The Mac has
   ~660 tasks. *All computers* shows only the Current computer's tasks.
6. **Idle CPU at about 130% on a list with crew rows** (R2-06). Infinite CSS sprite animations (breathe and blink)
   run on every crew avatar, including rows off screen. Pausing them takes the app from 1300 to 9 CPU ticks per 10 s.
7. **The Add crew member sheet breaks after the keyboard closes** (R2-07, R1-16 reproduced). The lower half goes
   blank for about 0.7 s, then the sheet comes back without its top and with grey bands.

## R1 re-check

| id | status | note |
|---|---|---|
| R1-01 | fixed | Send → the task page with *Claude Code is working* by 0.46 s (first frame captured), keyboard closed, no blank half. The clone path (a project from another computer) was not tested. |
| R1-02 | fixed | Tapping `r2qa@10.0.2.2` opens *Sign in to 10.0.2.2* with a password field within 3 s. A wrong password gives *Wrong password: try again* on the row and in the dialog. An unreachable host gives *Offline · Can't be reached from this phone* after about 15 s. Slowness is in R2-12. |
| R1-03 | fixed | After a cold start, Tasks lists the cloud computer's tasks. A new mismatch is in R2-04. |
| R1-04 | not re-verified | A computer was always open, so the *Open a computer first* state never showed. |
| R1-05 | likely fixed | Crew showed *No crew yet*, not the Mac's crew. It may have been the SSH computer's crew (R2-04). |
| R1-06 | fixed | Cold start `am start -W` TotalTime 1374 / 1025 / 1013 ms (load 4.6 / 4.1 / 3.9). Process CPU in the first 15 s: 3.6 / 3.0 / 3.7 s (round 1: about 42 s). The list was drawn by ≤2.17 s. |
| R1-07 | partly | iOS Add computer: fields in an inset group, full-width Add. On 375×667, Add is below the fold, and it touches the bottom edge at 390×844 (R2-11). The iOS preview shows no Scan option (Android has *Scan the code*); the preview may simply lack it. |
| R1-08 | fixed | Address input: `autocapitalize=off`, `autocorrect=off`, `spellcheck=false`, `inputmode=url`. |
| R1-09 | partly | The *Current* label stays on the cloud computer, but Tasks and Crew switch to the unreachable computer (R2-04). |
| R1-10 | not re-verified | No toast from another computer came while New task was open. |
| R1-11 | fixed | The list puts it under *Working* and the task page says *Claude Code is working*. The list row's subtitle reads *Using ToolSearch* (R2-19). |
| R1-12 | not tested | Needs a fresh sign-in, and the emulator must stay signed in. The preview mock skips the code step. |
| R1-13 | fixed | Hot resume TotalTime 149 / 74 / 243 / 152 / 198 ms. No black frame. |
| R1-14 | not tested | Needs a sign-in. |
| R1-15 | fixed | New task brings the keyboard up. |
| R1-16 | **not fixed** | Reproduced in the Add crew member sheet (R2-07). Not seen after Send in the task composer or after closing the keyboard in the Add computer sheet (6 frames each). |
| R1-17 | fixed | Dark theme: dark status and gesture bars. Landscape in dark: no grey bands, and the rail draws correctly. |
| R1-18 | fixed | The first screen leads with Cloud (Android and iOS). On Android, *Continue with Google* is tonal; the scenario says outlined (R2-20). |
| R1-19 | fixed | `-webkit-tap-highlight-color: rgba(0,0,0,0)` on body and buttons. |
| R1-20 | mostly fixed | No strip above the gesture bar, and the error replaces the hint with no jump. The status bar is still not dimmed under a sheet or dialog. |
| R1-21 | partly | Add crew member is a bottom sheet now, with an inline *Give them a name*. The layout bugs are R2-07 and R2-10. |
| R1-22 | fixed | A divider instead of the gap. |
| R1-23 | fixed | New copy. The error replaces the hint. The Remove dialog says *You can add it again later.* |
| R1-24 | fixed | Grey grouped background with white cells, gaps between sections, and Send is the filled arrow-up circle on iOS. The side-panel segments were not re-checked on iOS. |
| R1-25 | partly | State sits under the name at 412 dp. At 360 dp, *Mokhless-MacBook-P…* still truncates. The task header title runs into the ⋮ (*shell co…⋮*). |
| R1-26 | fixed | No favicon request in a full session. |

## New findings

### R2-01 · major · android · Back closes the open thing and also navigates

- **Steps:**
  - Tasks → ⋮ (*Select* menu) → Back.
  - Open a task → header ⋮ (bottom sheet) → Back.
  - In a task, Stop → *Stop Claude Code?* dialog → Back.
  - Computers → a row's ⋮ → Back.
  - Computers → + (Add computer sheet) → Back.
- **Expected:** Back closes only the menu, sheet or dialog.
- **Actual:**
  - The Tasks menu: the app exits to the home screen.
  - The task's sheet and the Stop dialog: they close and the task closes too, landing on the list.
  - The computer row menu: lands on Tasks.
  - The Add computer sheet: it closes and the app lands on Tasks.
  - The Tasks ⋮ menu also stays open across Home and reopening the app.
  - Screenshots: `r2-01-back-closes-and-leaves.png` (task sheet → Back → list, then list menu → Back → home) and
    `r2-01b-back-menu-exits-app.png`.
- **Area:** the phone Back handling in `packages/shell` (`PhoneNav.tsx` / `shell.tsx` back stack) against overlays in
  `packages/ui` (menu, sheet, alert). The overlay's back handler doesn't consume the event before the navigation
  handler sees it.

### R2-02 · major · android · No notification from a cloud computer in the background

- **Steps:** Settings → Notifications → turn on *Notifications on this phone* (this is the only place that asked for
  the Android permission in two rounds). On *Your cloud wisp*, New task *reply with the word pong*. Press Home.
- **Expected (MOB-09 and MOB-16):** a notification when the task finishes (`<project>: <title>`); MOB-16 also expects
  *Connected to Your cloud wisp* while it's open.
- **Actual:**
  - The task ended about 40 s after it was created.
  - No notification came within 95 s; `dumpsys notification` showed none from `dev.trywisp.mobile`.
  - logcat: `ActivityManager: freezing 19157 dev.trywisp.mobile` about 70 s after Home.
  - No foreground service runs for a grid computer.
  - Before the toggle, `POST_NOTIFICATIONS` was `granted=false` with no `USER_SET` flag, so it had never been asked
    in this install, even though `pm clear` + first open happened in round 1.
  - Screenshot: `r2-02-notifications-off.png`.
- **Area:** `Stay.java` starts `TunnelService` only for SSH computers (*"A grid computer has no tunnel to hold; one
  with push gets its alerts without the app running"*). No push channel exists in `mobile/` (no FCM/UnifiedPush), so a
  cloud computer has no path. The permission ask (MOB-09 *first visit asks*) is either missing or only in the tips
  card.

### R2-03 · major · both · The agent's question expired while the phone was away

- **Steps:** New task on the cloud computer: *Ask me which of two names I prefer, Orca or Heron, using your
  AskUserQuestion tool. Then write the answer to r2qa-name.txt*. Press Home right after the first step shows (about
  40 s in). Come back about 60 s later.
- **Expected:** the question waits (ADR: `MCP_TOOL_TIMEOUT` 604800000 since #1349), and the phone gets a
  notification.
- **Actual:**
  - The agent (Claude Code 2.1.337, `runtime.turns`: turn `ms` 68007) said *"wisp's ask_user: … it timed out before
    an answer came back"* and ended **Blocked**.
  - The step still reads *Waiting for your answer* in red.
  - Asked again with the app in front, the question showed about 35 s after the follow-up, was still open at 70 s
    or more, and the answer *Orca* was taken at once (bubble in ≤0.14 s, file written, diff shown).
  - So the expiry happens when no phone is watching, or on the first ask. The cloud box's wisp version wasn't
    checked; #1349 is in alpha.29.
  - Screenshot: `r2-03-ask-timed-out.png`.
- **Area:** `plugins/mcp/host` ask_user wait and `plugins/claude/host/src/launch.rs` (`MCP_TOOL_TIMEOUT`) on the
  deployed cloud image; the client's leave/background path (`WispSsh.leave` logged at backgrounding).

### R2-04 · major · both · Tasks and Crew follow an unreachable computer that isn't Current

- **Steps:** With *Your cloud wisp* Current, add `me@10.255.255.1` and tap it. It ends *Offline · Can't be reached
  from this phone*, and the cloud computer keeps *Current*. Open Tasks.
- **Expected:** Tasks shows the Current computer (the R1-03 decision).
- **Actual:** the header reads **10.255.255.1 ▾** and the body *No tasks on 10.255.255.1 yet*, while Computers still
  shows *Your cloud wisp · Online · Current* (`r2-04-tasks-not-current.png`). Crew showed an empty crew with no
  computer name.
- **Area:** `packages/shell/src/frame/run-on.ts` / `destinations.ts` (the opened computer is set at tap time, not on
  success) against `mobile/web/src` Computers' Current.

### R2-05 · major · both · "Show tasks from" another computer says it has none

- **Steps:** Tasks header ▾ → *Show tasks from* → *Mokhless-MacBook-Pro*.
- **Expected:** the Mac's tasks.
- **Actual:** **No tasks on Mokhless-MacBook-Pro yet** stays for 15 s or more (`r2-05-show-tasks-from-empty.png`).
  Opening the Mac from Computers lists 1 working, 1 scheduled, 323 done and 334 archived. *All computers* shows only
  the Current computer's 8 tasks.
- **Area:** since R1 *only the Current one syncs* (`packages/client/src/peers.ts`, `first-paint.ts`), but the picker
  still filters the Current computer's rows by origin. It should open that computer, or say it isn't loaded.

### R2-06 · major · both · Sprite animations burn CPU while idle

- **Steps:** open the Mac's Tasks with the Done group expanded (many *Scout · Check-in* rows with crew avatars). Leave
  it idle.
- **Actual:**
  - `document.getAnimations()`: 32 running infinite animations (`k-sp-breathe`, `kit-sp-blink`), most on rows off
    screen (y −535 … 1358).
  - App process CPU: 1300 ticks per 10 s (130%; `top -H`: `Chrome_InProcGpu` 88%, `RenderThread` 32%).
  - With every animation paused over CDP: **9 ticks per 10 s**. Load was 12.
  - During scrolling and typing: long tasks of 50–318 ms. Search typing gave a 58–127 ms long task per key.
  - `prefers-reduced-motion` is not honoured by these two rules.
  - Battery drain on real phones, and the likely cause of the freezes under load the perf fixer saw (no freeze
    reproduced with letters or Back).
  - Screenshot: `r2-06-sprite-rows.png`.
- **Area:** `packages/ui/src/css/crew.css:24,33` and `home.css:78`. Pause them off screen
  (`content-visibility`/IntersectionObserver), stop them in lists, add `prefers-reduced-motion`.

### R2-07 · major · android · The Add crew member sheet breaks after the keyboard closes (R1-16)

- **Steps:** Crew → *Add member* (keyboard comes up on Name) → Back to close the keyboard.
- **Actual:**
  - At 0.71 s the sheet keeps its top half and the bottom half is blank white.
  - From 1.39 s on it stays broken: no rounded top or handle, the page's empty-state icon shows through above it,
    the content is narrower than the screen, and the background is split grey and light.
  - Tapping *Add to crew* still works (*Give them a name*).
  - Screenshots: `r2-07-crew-sheet-keyboard-close.png`, `r2-07b-crew-sheet-broken.png`.
- **Area:** `packages/ui/src/crew/Editor.tsx` inside the phone Sheet (`overlays.css`, keyboard inset handling in
  `mobile/web/src` keyboard / `platform/android.ts`).

### R2-08 · minor · android · Offline SSH computers keep reconnecting in the background, under "Connected to"

- **Steps:** add two SSH computers that fail (unreachable, wrong password). Make the cloud computer Current again.
- **Actual:**
  - `WispSsh.connect` for both SSH ids repeats every 15–45 s (six each in a few minutes, each a rejected result).
  - The rows flip back to *Connecting*.
  - The foreground notification reads **Connected to 10.255.255.1** (*Stays open so wisp can tell you…*) while that
    host was never reachable.
  - Screenshot: `r2-08-offline-ssh-reconnecting.png`.
- **Area:** the reconnect loop in `mobile/web/src` (bridge and Stay connected) and `TunnelService` title (it should
  say *Connecting* or not start before success).

### R2-09 · minor · both · A file in a result: tapping it does nothing, and "Open in editor" fails silently

- **Steps:** in a finished task's *Files* card, tap `r2qa-name.txt`, then tap its ↗ icon.
- **Actual:**
  - The first tap only reveals the ↗ (aria *Open in editor*).
  - The ↗ calls `WispSsh.openExternal`, which rejects (`console.error` in the WebView). Nothing shows on screen.
  - The diff is reachable only through the *1 file +1 −0* chip under the header.
  - The same *Open in editor* buttons exist in the iOS look. MOB-06 says the phone drops desktop-only editor actions.
  - Screenshot: `r2-09-file-row-open-in-editor.png`.
- **Area:** the result Files block (`plugins/shell-task/ui`) phone variant: a tap on the row should open the diff, and
  *Open in editor* should go on phones.

### R2-10 · minor · android · The Add crew member sheet opens scrolled to its bottom with a gap

On *Add member*, the first frame shows the sheet scrolled to *Next / Add to crew*, its top cut off and a grey gap
above the keyboard (`r2-10-crew-sheet-opens-scrolled.png`). About 2 s later it jumps to the top. It has an inner
scroll area, and the actions are under the keyboard while you type the name.

### R2-11 · minor · ios · The Add computer sheet doesn't fit an iPhone SE, and Add touches the bottom edge

At 375×667 the sheet covers half the screen and **Add** is below the fold, so the user has to scroll inside the sheet
(`r2-11-ios-add-se.png`). At 390×844 the Add button's bottom is at 838 of 844, with no home-indicator space; the
preview has no safe-area insets, so check on TestFlight. The fields are filled inputs inside a grey group cell,
labels above: a nested look rather than iOS form rows.

### R2-12 · minor · android · The SSH password dialog is slow and unfocused

- The password field isn't focused when the dialog opens, so no keyboard comes up (`activeElement` is a DIV).
- After **Sign in** with a wrong password, the row keeps *Needs your password once* for about 10 s, then
  *Connecting*, and *Wrong password* lands about 28 s after the tap. The only pending sign is a spinner in place of
  Sign in.
- The bottom nav rides above the keyboard while the dialog is open.
- Screenshot: `r2-12-ssh-password.png`.

### R2-13 · polish · both · The Changes panel is the desktop git panel

In the side panel's Changes tab: Stage and Viewed checkboxes, a black **Commit** button (no other button in the phone
app looks like it), *Open file…* cut off, and a white inner card on the tinted sheet with side margins. It also says
*Reading the changes…* for about 3 s on a one-line diff (`r2-13-changes-panel.png`).

### R2-14 · polish · both · The floating "Comment on this" bubble covers content

A round comment button floats over the text and the Files card's top-right corner (`r2-14-comment-bubble.png`, and in
the iOS look too).

### R2-15 · polish · both · "Add a wisp Cloud account" moves into the "Over SSH" group

With an SSH computer saved, the *Add a wisp Cloud account* tile sits in the *Over SSH* group instead of under *wisp
Cloud* (`r2-15-cloud-tile-in-ssh.png`).

### R2-16 · polish · both · The turn's ⋮ menu repeats the icon row

The More menu under a turn lists Agent notes, Restore, Fork, Copy turn as Markdown, Good and Bad, which are the six
icons right next to it. *Copy* and *Copy turn as Markdown* share an icon (`r2-16-turn-menu-dup.png`).

### R2-17 · polish · android · A long list flashes blank on fling, and pull-to-refresh draws over a row

The Mac's Done list: after a fling, the lower half is blank for a moment (`r2-17-fling-blank.png`). 15 frames took
over 100 ms (max 333 ms), with long tasks of 65–187 ms, at load 10. A swipe down on a collapsed list shows the
refresh spinner on top of the first row's title.

### R2-18 · polish · both · Words and icons that don't match

- Settings' computer row uses a laptop icon for *Your cloud wisp*; Computers uses a cloud icon
  (`r2-19-settings-laptop-icon.png`).
- The avatar menu's first row reads *wisp Grid · Your machines, keys and links* (desktop word *machines*).
- The Crew header has no computer name; Tasks has one.
- The tab is *Stuff* and the page title is *My Stuff*.
- The list row's subtitle shows the internal tool name (*Using ToolSearch*).
- The running counter shows *11ms* or *567ms* for the first second.
- *Notifications* holds a *Phone* row while Settings also has a *Phone* page.
- The aria label *Switch project (CtrlP)* names a keyboard shortcut on a phone.
- Run steps read *Took 1 action*, *Ran 1 command* and *1 ran* in one turn.

### R2-19 · polish · android · The status bar isn't dimmed under sheets and dialogs

The scrim stops under the status bar (white over a grey page) for every sheet and dialog. This is what's left of
R1-20.

### R2-20 · polish · android · Continue with Google is tonal, not outlined

On the first screen (`r2-20-first-screen-android.png`) both buttons are filled (primary and tonal). MOB-03 says the
second is outlined.

### R2-21 · polish · android · The avatar keeps a focus ring after Settings

Back from Settings leaves a blue focus ring around the avatar button.

## Passed (measured)

- **Cold start:** TotalTime 1013–1374 ms, list drawn ≤2.17 s, 3.0–3.7 s CPU in the first 15 s (load 3.9–4.6). Round 1:
  8.6–11 s and about 42 s CPU.
- **Hot resume:** 74–243 ms (round 1: 1713 ms). No black frame.
- **New task → task page:** ≤0.46 s from the Send tap. Follow-up Send: ≤0.69 s to the queued bubble and *working*.
- **Answering a live question:** the answer bubble shows in ≤0.14 s, and the agent finished and wrote the file (1m41s, $0.04).
- **Stop:** the confirm shows by 0.85 s. *Stopped · Partly done* by 1.4 s after confirming.
- **Diff:** the chip opens the side sheet at once; content after about 3 s.
- **Opening the Mac (about 660 tasks) from Computers:** the list painted ≤0.8 s.
- **Search typing on the Mac list:** each key lands; long tasks of 58–127 ms per key at load 10. No freeze with letters
  or Back.
- **Notifications toggle:** the Android permission dialog comes up, and Allow turns the switch On.
- **Remove from this phone:** confirm, toast, row gone, for both test computers.
- **First screen (preview):** both looks, light and dark, no sideways overflow at 390, 375 and 360 wide.
- **Console:** no page exceptions and no favicon 404. The only errors are rejected `WispSsh.connect` and
  `openExternal` results (R2-08, R2-09) and one `ERR_CONNECTION_ABORTED` on `/api/events` while in the background.

## Not tested, and why

- **Sign-in sheet, device code, Custom Tab (R1-12, R1-14):** the emulator must stay signed in. The preview mock signs
  in without a code.
- **New task with a project from another computer** (the R1-01 clone path): it would clone onto the cloud box. Not
  done this round.
- **An approval:** Full auto never asked for one.
- **Tapping a notification:** none arrived (R2-02).
- **A successful SSH connect, and Scan the code:** no test account with a known password, and no camera.
- **R1-04 and R1-10:** their states never came up.
- **A native iOS app:** no Xcode. iOS was checked only in the WebKit preview with mock data.
- **Release-build logging:** the debug build logs every bridge result to logcat (`Capacitor/Console`), including the
  grid token returned by `WispSsh.connect`. Capacitor's default `loggingBehavior: debug` should keep this out of
  release builds; confirm on the Play/TestFlight build.

## State left behind

- The emulator: same debug build, signed in as `m0xoo`, *Your cloud wisp* Current, Tasks list, light theme, portrait,
  auto-rotate off, `wm size` and `wm density` reset.
- **Notifications permission is now granted** and *Notifications on this phone* is On (round 1 had it never asked).
- Both test SSH computers (`me@10.255.255.1`, `r2qa@10.0.2.2`) were removed.
- Tasks created on the cloud box (project wisp-2):
  - *Orca vs Heron name choice* (two turns; wrote `r2qa-name.txt` in its worktree).
  - *R2QA stop test: run the shell command sleep 120 then reply done* (stopped).
  - *R2QA notify test: reply with the word pong*.
- The vite preview on :5197 was stopped, and the adb forward `tcp:9233` was removed.
